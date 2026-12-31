//! autobrr, asked over its API: the live instance the operator set up, which reads the
//! trackers' announce channels and grabs, and the decider beside it, which holds the
//! operator's indexers and filters mirrored and decides a replayed line without grabbing. A
//! test puts a filter of its own in the decider, runs a line the tracker's definition proves
//! its patterns with through it, and takes it out again.

pub mod api;
pub mod counted;
pub mod decided;
pub mod destinations;
pub mod heard;
pub mod hex;
pub mod instant;
pub mod kept;
pub mod keys;
pub mod known;
pub mod level;
pub mod limits;
pub mod log;
pub mod making;
pub mod mirror;
pub mod released;
pub mod replay;
pub mod rules;
pub mod scrub;
pub mod token;
pub mod window;
pub mod wire;

use std::path::Path;
use std::sync::{Arc, Mutex as Held, PoisonError};

use async_trait::async_trait;
use lemonfiber_adapter_kit::shared::Shared;
use lemonfiber_ports::http::{Http, Method};
use lemonfiber_ports::random::Random;
use lemonfiber_ports::service::{
    AnnounceChannel, AnnounceChannelState, AnnounceChoices, AnnounceDecision, AnnounceDestination,
    AnnounceDestinations, AnnounceFilter, AnnounceReplay, AnnounceTested, AnnounceUnparsed,
    Announcing, CredentialTaken, Failure, Handed, HandedFilters, HeldMatch, OriginalStanding,
    OriginalSwitch, SettledFilter, TEST_FILTER,
};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use api::{Account, Api, Instance};
use decided::Decided;
use heard::{Patterns, Tally};
use kept::Kept;
use known::{Announced, Tracker};
use log::Log;
use mirror::{Mirror, Mirrored, Operator};
use replay::Against;
use wire::{Downloader, Filter, Indexer, Message, Network, Release, Releases};

/// What a failure names the live instance.
pub const LIVE: &str = "autobrr";

/// What a failure names the decider.
pub const DECIDER: &str = "autobrr-decider";

/// The scopes the adapter's key on the live instance holds.
pub const LIVE_SCOPES: &[&str] = &[
    "downloaders:write",
    "filters:write",
    "indexers:write",
    "irc:write",
    "releases:read",
];

/// The file the decider's account is kept in, in the adapter's configuration directory.
pub const DECIDER_ACCOUNT: &str = "decider-account.json";

/// The scopes the adapter's key on the decider holds.
pub const DECIDER_SCOPES: &[&str] = &["filters:write", "indexers:write", "irc:write"];

/// Where each autobrr answers and keeps its configuration, in the adapter's container.
#[derive(Debug, Clone)]
pub struct Places {
    /// Where the live instance answers.
    pub live_at: String,
    /// Its configuration directory.
    pub live_directory: std::path::PathBuf,
    /// Where the decider answers.
    pub decider_at: String,
    /// Its configuration directory.
    pub decider_directory: std::path::PathBuf,
    /// Where the decider reaches the adapter.
    pub reached_at: String,
}

/// autobrr, and the decider beside it.
pub struct Autobrr {
    live: Arc<Api>,
    limits: Arc<limits::Limits>,
    decider: Api,
    live_directory: Shared,
    log: Log,
    decided: Arc<Decided>,
    reached_at: String,
    configuration: std::path::PathBuf,
    key: String,
    kept: Kept,
    mirrored: Mutex<Option<Mirrored>>,
    tally: Held<Tally>,
    keeping: Mutex<()>,
    replaying: Mutex<()>,
}

/// The lines the live instance keeps of one channel a tracker announces in.
struct Heard<'a> {
    /// The network the channel is on.
    network: &'a Network,
    /// The tracker announcing in it.
    tracker: &'a Tracker,
    /// How the tracker announces in it.
    announced: &'a known::Announced,
    /// The lines kept of it.
    lines: Vec<Message>,
}

impl Autobrr {
    /// The two autobrrs `places` names, asked through `http`, under the plugin's `key`:
    /// the live one signed in to with the account the core wrote to `configuration`, the
    /// adapter's own directory, and the decider with one the adapter makes from `random`
    /// and keeps there.
    #[must_use]
    pub fn new(
        (http, random): (&Arc<dyn Http>, Arc<dyn Random>),
        places: Places,
        configuration: &Path,
        key: String,
    ) -> Self {
        let decider_directory = Shared::at(&places.decider_directory);
        let live = Arc::new(Api::new(
            Instance {
                at: places.live_at,
                service: LIVE,
                scopes: LIVE_SCOPES,
                account: Account::Minted,
            },
            Arc::clone(http),
            configuration,
        ));
        let matched = making::Matched {
            live: Arc::clone(&live),
            kept: Kept::in_directory(configuration),
        };
        Self {
            limits: Arc::new(limits::Limits::kept_in(configuration, Arc::new(matched))),
            live,
            decider: Api::new(
                Instance {
                    at: places.decider_at,
                    service: DECIDER,
                    scopes: DECIDER_SCOPES,
                    account: Account::Made {
                        file: DECIDER_ACCOUNT,
                        random,
                    },
                },
                Arc::clone(http),
                configuration,
            ),
            live_directory: Shared::at(&places.live_directory),
            log: Log::in_directory(&decider_directory),
            decided: Arc::new(Decided::proved_in(configuration)),
            reached_at: places.reached_at,
            configuration: configuration.to_path_buf(),
            key,
            kept: Kept::in_directory(configuration),
            mirrored: Mutex::new(None),
            tally: Held::new(Tally::default()),
            keeping: Mutex::new(()),
            replaying: Mutex::new(()),
        }
    }

    /// The calls the decider makes back.
    #[must_use]
    pub fn decided(&self) -> Arc<Decided> {
        Arc::clone(&self.decided)
    }

    /// Put the adapter's key on each autobrr away, as the adapter stops.
    ///
    /// # Errors
    ///
    /// [`Failure`] of the first that did not put it away, both having been asked.
    pub async fn leave(&self) -> Result<(), Failure> {
        let (live, decider) = tokio::join!(self.live.leave(), self.decider.leave());
        live.and(decider)
    }

    /// Whether the live instance answers.
    pub async fn answers(&self) -> bool {
        self.live.answers().await
    }

    /// What the adapter keeps.
    async fn what_is_kept(&self) -> Result<kept::Held, Failure> {
        self.kept.read().await.map_err(|why| self.unkept(&why))
    }

    /// Keep `held`, replacing what the adapter kept.
    async fn keep(&self, held: &kept::Held) -> Result<(), Failure> {
        self.kept.write(held).await.map_err(|why| self.unkept(&why))
    }

    /// What is said where the decider's log cannot be read.
    fn unlogged(&self, why: &impl std::fmt::Display) -> Failure {
        self.decider
            .refused(&format!("its log could not be read: {why}"))
    }

    /// What is said where what the adapter keeps cannot be read or written.
    fn unkept(&self, why: &lemonfiber_adapter_kit::shared::Unshared) -> Failure {
        self.live
            .refused(&format!("what the adapter keeps could not be kept: {why}"))
    }

    /// Hold the live instance at [`level::LEVEL`], write the operator's tracker keys where
    /// they changed, and count and keep what its channels were heard with.
    ///
    /// # Errors
    ///
    /// [`Failure`] saying what could not be done, and nothing secret.
    pub async fn look(&self) -> Result<(), Failure> {
        let _keeping = self.keeping.lock().await;
        self.keys_written(false).await?;
        level::hold(&self.live_directory).await.map_err(|why| {
            self.live.refused(&format!(
                "its configuration could not be held at {}: {why}",
                level::LEVEL
            ))
        })?;
        let (_, networks, trackers) = self.known().await?;
        let heard = self.heard(&networks, &trackers).await?;
        self.counted(&heard)
    }

    /// The live instance's indexers, networks, and the trackers they announce.
    async fn known(&self) -> Result<(Vec<Indexer>, Vec<Network>, Vec<Tracker>), Failure> {
        let indexers: Vec<Indexer> = self.live.get("/api/indexer").await?;
        let networks: Vec<Network> = self.live.get("/api/irc").await?;
        let trackers = known::trackers(&indexers);
        Ok((indexers, networks, trackers))
    }

    /// The lines the live instance keeps of each channel a tracker announces in.
    async fn heard<'a>(
        &self,
        networks: &'a [Network],
        trackers: &'a [Tracker],
    ) -> Result<Vec<Heard<'a>>, Failure> {
        let mut heard = Vec::new();
        for network in networks {
            for channel in &network.channels {
                let Some((tracker, announced)) =
                    known::announcing(trackers, network, &channel.name)
                else {
                    continue;
                };
                let lines: Vec<Message> = self
                    .live
                    .get(&format!(
                        "/api/irc/network/{}/channel/{}/history",
                        network.id,
                        channel_in_path(&channel.name)
                    ))
                    .await?;
                heard.push(Heard {
                    network,
                    tracker,
                    announced,
                    lines,
                });
            }
        }
        Ok(heard)
    }

    /// Count the lines `heard` holds that no pattern of their tracker's reads.
    fn counted(&self, heard: &[Heard<'_>]) -> Result<(), Failure> {
        let mut tally = self.tally.lock().unwrap_or_else(PoisonError::into_inner);
        for one in heard {
            let patterns = Patterns::of(&one.tracker.name, one.announced)
                .map_err(|why| self.live.refused(&why))?;
            tally.count(
                (&one.network.name, &one.announced.name),
                one.announced,
                &patterns,
                &one.lines,
            );
        }
        Ok(())
    }

    /// The release log, newest first, as far back as `filters` need.
    async fn releases_for(
        &self,
        filters: &[Filter],
        windows: &[Option<window::Window>],
    ) -> Result<Vec<Release>, Failure> {
        let mut releases: Vec<Release> = Vec::new();
        let mut cursor = 0;
        loop {
            let page: Releases = self
                .live
                .get(&format!(
                    "/api/release?limit={}&cursor={cursor}",
                    released::PAGE
                ))
                .await?;
            let full = page.data.len() >= released::PAGE;
            releases.extend(page.data);
            let done = !full
                || page.next_cursor <= 0
                || releases.len() >= released::MOST
                || released::reaches_back(&releases, filters, windows);
            if done {
                return Ok(releases);
            }
            cursor = page.next_cursor;
        }
    }

    /// Where the decider calls back, with the token it proves itself with.
    fn hook(&self) -> Result<String, Failure> {
        let token = self.decided.token().ok_or_else(|| {
            self.decider
                .refused("the token the decider calls back with is not written")
        })?;
        Ok(format!("{}{}/{token}", self.reached_at, decided::PATH))
    }

    /// The decider, holding what the live instance holds now.
    async fn mirrored(&self) -> Result<Mirrored, Failure> {
        let hook = self.hook()?;
        let operator = Operator::read(&self.live).await?;
        let digest = operator.digest(&hook);
        let mut held = self.mirrored.lock().await;
        if let Some(mirrored) = held.as_ref().filter(|mirrored| mirrored.from == digest) {
            return Ok(mirrored.clone());
        }
        let mirrored = mirror::mirror(&self.decider, &operator, &hook).await?;
        *held = Some(mirrored.clone());
        Ok(mirrored)
    }

    /// The decision on `replayed`, by the decider.
    async fn decide(&self, replayed: &AnnounceReplay) -> Result<AnnounceDecision, Failure> {
        let (_, _, trackers) = self.known().await?;
        let Some((tracker, announced)) = trackers
            .iter()
            .filter(|tracker| tracker.named(&replayed.tracker))
            .find_map(|tracker| {
                tracker
                    .channels
                    .first()
                    .map(|announced| (tracker, announced))
            })
        else {
            return Ok(AnnounceDecision::Unparsed);
        };
        let lines: Vec<&str> = replayed.line.lines().collect();
        if lines.len() != announced.lines.len().max(1) {
            return Ok(AnnounceDecision::Unparsed);
        }
        let mirrored = self.mirrored().await?;
        if let Some(asked) = replayed.filter.as_deref() {
            if !mirrored.filters.iter().any(|filter| filter.name == asked) {
                return Err(self
                    .live
                    .refused(&format!("autobrr holds no filter named {asked}")));
            }
        }
        self.held_against(
            &mirrored,
            (tracker, announced),
            &lines,
            replayed.filter.as_deref(),
        )
        .await
    }

    /// The decision on `lines`, announced by the tracker as it announces, by the filters
    /// `mirrored` names, or by the one `filter` names.
    async fn held_against(
        &self,
        mirrored: &Mirrored,
        (tracker, announced): (&Tracker, &Announced),
        lines: &[&str],
        filter: Option<&str>,
    ) -> Result<AnnounceDecision, Failure> {
        let network = mirror::network_of(mirrored, tracker).ok_or_else(|| {
            self.decider.refused(&format!(
                "the decider holds no network {} announces on",
                tracker.name
            ))
        })?;
        let from = self
            .log
            .read()
            .await
            .map_err(|why| self.unlogged(&why))?
            .len();
        self.decided.open();
        let decision = self
            .replayed(
                lines,
                network,
                &announced.name,
                from,
                mirrored,
                Against {
                    tracker: &tracker.name,
                    identifier: &tracker.identifier,
                    filter,
                },
            )
            .await;
        self.decided.close();
        decision
    }

    /// The decision on the lines the definition of the tracker proves its patterns with, by
    /// a filter of the test's own that wants the release they announce, taken out of the
    /// decider again; none where it proves them with none. The decider is mirrored anew after
    /// a test that ended before its filter was out.
    async fn tested(
        &self,
        (tracker, announced): (&Tracker, &Announced),
    ) -> Result<Option<AnnounceTested>, Failure> {
        let Some((lines, wanted)) = heard::proven(announced) else {
            return Ok(None);
        };
        let mut mirrored = self.mirrored().await?;
        let place = mirrored.filters.len();
        let test = mirror::Test {
            identifier: &tracker.identifier,
            wanted: &wanted,
            hook: &self.hook()?,
            place,
        };
        let as_before = self.mirrored.lock().await.take();
        let id = mirror::put_test(&self.decider, &test).await?;
        mirrored.filters.push(Mirror {
            name: TEST_FILTER.to_owned(),
            enabled: true,
            identifiers: vec![tracker.identifier.clone()],
        });
        let decision = self
            .held_against(&mirrored, (tracker, announced), &lines, Some(TEST_FILTER))
            .await;
        let path = format!("/api/filters/{id}");
        let removed = self.decider.tell(Method::Delete, &path, None).await;
        if removed.is_ok() {
            *self.mirrored.lock().await = as_before;
        }
        Ok(Some(AnnounceTested {
            line: lines.join("\n"),
            filter: TEST_FILTER.to_owned(),
            decision: decision?,
        }))
    }

    async fn replayed(
        &self,
        lines: &[&str],
        network: i64,
        channel: &str,
        from: usize,
        mirrored: &Mirrored,
        against: Against<'_>,
    ) -> Result<AnnounceDecision, Failure> {
        let path = format!(
            "/api/irc/network/{network}/channel/{}/announce/process",
            channel_in_path(channel)
        );
        for line in lines {
            self.decider
                .tell(Method::Post, &path, Some(&json!({ "msg": line })))
                .await?;
        }
        let started = tokio::time::Instant::now();
        loop {
            self.decided.told_within(replay::LOOK_EVERY).await;
            let written = self
                .log
                .since(from)
                .await
                .map_err(|why| self.unlogged(&why))?;
            let seen = log::seen(&written);
            let passed = started.elapsed() >= replay::BOUND;
            if let Some(decision) = replay::decided(
                &mirrored.filters,
                &seen,
                &self.decided.called(),
                against,
                passed,
            ) {
                return Ok(decision);
            }
        }
    }

    /// The live instance's download clients.
    async fn downloaders(&self) -> Result<Vec<Downloader>, Failure> {
        self.live.get("/api/downloaders").await
    }

    /// Write each of `taken` over the download client of its id, leaving everything else of it.
    async fn written_over(&self, taken: &[(i64, Downloader)]) -> Result<(), Failure> {
        if taken.is_empty() {
            return Ok(());
        }
        let whole: Vec<Value> = self.live.get("/api/downloaders").await?;
        let over = |(id, downloader): &(i64, Downloader)| {
            let held = whole.iter().find(|one| one["id"] == *id)?;
            Some(destinations::written_over(held, downloader))
        };
        for over in taken.iter().filter_map(over) {
            self.live
                .tell(Method::Put, "/api/downloaders", Some(&over))
                .await?;
        }
        Ok(())
    }

    /// Write the operator's tracker keys where they differ from those last written.
    async fn keys_written(&self, dry_run: bool) -> Result<bool, Failure> {
        let written = lemonfiber_adapter_kit::upstream_in(&self.configuration)
            .ok()
            .and_then(|mut parts| parts.remove(keys::TRACKER_KEYS))
            .unwrap_or_default();
        let read = keys::read(&written).map_err(|why| self.live.refused(&why))?;
        let (indexers, networks, trackers) = self.known().await?;
        let ids: Vec<String> = indexers
            .iter()
            .map(|indexer| format!("{}:{}", indexer.identifier, indexer.id))
            .collect();
        let digest = destinations::digest_of(&self.key, &[written.as_str(), &ids.join(",")]);
        let mut held = self.what_is_kept().await?;
        if held.keys == digest {
            return Ok(false);
        }
        if dry_run {
            return Ok(true);
        }
        keys::write(&self.live, &read, (&indexers, &networks, &trackers)).await?;
        held.keys = digest;
        self.keep(&held).await?;
        Ok(true)
    }
}

/// The marks a channel's name carries in a path as they are: autobrr finds no channel by a
/// name in which one of them is escaped.
const UNESCAPED: &[u8] = b".-_~$&+,:;=@";

/// `channel` as autobrr's API names it in a path: without its `#`, every byte that is not
/// a letter, a digit or one of [`UNESCAPED`] escaped.
#[must_use]
pub fn channel_in_path(channel: &str) -> String {
    channel
        .trim_start_matches('#')
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || UNESCAPED.contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[async_trait]
impl Announcing for Autobrr {
    async fn channels(&self) -> Result<Vec<AnnounceChannel>, Failure> {
        let (_, networks, trackers) = self.known().await?;
        Ok(networks
            .iter()
            .flat_map(|network| {
                network
                    .channels
                    .iter()
                    .map(move |channel| (network, channel))
            })
            .filter_map(|(network, channel)| {
                let (tracker, _) = known::announcing(&trackers, network, &channel.name)?;
                Some(AnnounceChannel {
                    network: network.name.clone(),
                    name: channel.name.clone(),
                    tracker: tracker.name.clone(),
                    state: if network.connected && channel.monitoring {
                        AnnounceChannelState::Connected
                    } else {
                        AnnounceChannelState::Disconnected
                    },
                    last_line: channel.last_announce.as_deref().and_then(instant::instant),
                })
            })
            .collect())
    }

    async fn filters(&self) -> Result<Vec<AnnounceFilter>, Failure> {
        self.filters_read().await
    }

    async fn held(&self) -> Result<Vec<HeldMatch>, Failure> {
        let releases = self.releases_for(&[], &[]).await?;
        Ok(released::held(&releases))
    }

    async fn unparsed(&self) -> Result<AnnounceUnparsed, Failure> {
        let (_, networks, trackers) = self.known().await?;
        let heard = self.heard(&networks, &trackers).await?;
        self.counted(&heard)?;
        let lines = self
            .tally
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unread();
        Ok(AnnounceUnparsed { lines })
    }

    async fn destinations(&self) -> Result<Vec<AnnounceDestination>, Failure> {
        let held = self.what_is_kept().await?;
        let mut answered = Vec::new();
        for downloader in self.downloaders().await? {
            let left = held.left.contains(&downloader.name);
            if !left && !held.destinations.contains_key(&downloader.name) {
                continue;
            }
            let body = serde_json::to_value(&downloader).unwrap_or(Value::Null);
            let tested = self
                .live
                .answered(Method::Post, "/api/downloaders/test", &body)
                .await?;
            let credential = if tested.is_success() {
                CredentialTaken::Accepted
            } else {
                let why = scrub::message(&tested.body)
                    .unwrap_or_else(|| format!("autobrr answered {}", tested.status));
                CredentialTaken::Refused { why }
            };
            answered.push(AnnounceDestination {
                name: downloader.name,
                credential,
                left,
            });
        }
        Ok(answered)
    }

    async fn reload(&self) -> Result<Vec<AnnounceFilter>, Failure> {
        self.filters().await
    }

    async fn replay(&self, replayed: &AnnounceReplay) -> Result<AnnounceDecision, Failure> {
        let _replaying = self.replaying.lock().await;
        self.decide(replayed).await
    }

    async fn test_line(&self, tracker: &str) -> Result<Option<AnnounceTested>, Failure> {
        let _replaying = self.replaying.lock().await;
        let (_, _, trackers) = self.known().await?;
        let announcing = trackers
            .iter()
            .filter(|one| one.named(tracker))
            .find_map(|one| one.channels.first().map(|announced| (one, announced)));
        match announcing {
            Some(announcing) => self.tested(announcing).await,
            None => Ok(None),
        }
    }

    async fn use_destinations(&self, given: &AnnounceDestinations) -> Result<Handed, Failure> {
        let written: Vec<Downloader> = given
            .destinations
            .iter()
            .map(destinations::downloader)
            .collect::<Result<_, _>>()
            .map_err(|why| self.live.refused(&why))?;
        let _keeping = self.keeping.lock().await;
        let held = self.downloaders().await?;
        let keys_changed = self.keys_written(given.dry_run).await?;
        let mut kept = self.what_is_kept().await?;
        let plan = destinations::plan(
            &held,
            &written,
            (&kept.destinations, &kept.taken),
            &self.key,
        )
        .map_err(|why| self.live.refused(&why))?;
        if given.dry_run || plan.is_empty() {
            return Ok(if plan.is_empty() && !keys_changed {
                Handed::Unchanged
            } else {
                Handed::Changed
            });
        }
        for downloader in &written {
            kept.destinations
                .entry(downloader.name.clone())
                .or_default();
            kept.left.remove(&downloader.name);
        }
        for (_, downloader) in &plan.taken {
            kept.taken.insert(downloader.name.clone());
        }
        self.keep(&kept).await?;
        self.written_over(&plan.taken).await?;
        for (id, downloader) in &plan.replaced {
            self.live
                .tell(
                    Method::Put,
                    "/api/downloaders",
                    Some(&destinations::body(downloader, Some(*id))),
                )
                .await?;
        }
        for downloader in &plan.added {
            self.live
                .tell(
                    Method::Post,
                    "/api/downloaders",
                    Some(&destinations::body(downloader, None)),
                )
                .await?;
        }
        for id in &plan.removed {
            self.live
                .tell(Method::Delete, &format!("/api/downloaders/{id}"), None)
                .await?;
        }
        kept = self.what_is_kept().await?;
        kept.destinations = written
            .iter()
            .map(|downloader| {
                (
                    downloader.name.clone(),
                    destinations::digest(&self.key, downloader),
                )
            })
            .collect();
        kept.taken
            .retain(|name| kept.destinations.contains_key(name));
        for downloader in &plan.added {
            kept.taken.remove(&downloader.name);
        }
        kept.left.extend(plan.left);
        self.keep(&kept).await?;
        Ok(Handed::Changed)
    }

    async fn choices(&self) -> Result<AnnounceChoices, Failure> {
        self.what_a_filter_is_made_of().await
    }

    async fn use_filters(&self, given: &HandedFilters) -> Result<Vec<SettledFilter>, Failure> {
        self.filters_held(given).await
    }

    async fn switch_original(&self, given: &OriginalSwitch) -> Result<OriginalStanding, Failure> {
        self.original_switched(given).await
    }
}

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
