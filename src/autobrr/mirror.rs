//! The operator's indexers, networks and filters, mirrored from autobrr into the decider.
//!
//! The decider holds every indexer with a stand-in for each of its settings, so no real
//! key reaches it, and every filter with its actions replaced by one webhook to the
//! adapter naming the filter by its place, holding no cap, no delay, no external check,
//! no duplicate profile and no smart-episode check, each of which would hold the
//! decider's own replays against one another.
//!
//! It holds every network enabled, as autobrr reads a line only on a network it has
//! started, and under its server, as autobrr finds a tracker by its server; but with a
//! stand-in nick, no password, account or invite command, and a bouncer on the decider's
//! own loopback where nothing listens, so it never connects to the server it names.

use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Failure, TEST_FILTER};

use super::api::Api;
use super::known::Tracker;
use super::wire::{Filter, Indexer, Network};

/// What every setting of an indexer the decider holds, and the nick of every network it
/// holds, is set to.
pub const STAND_IN: &str = "decider";

/// Where every network the decider holds connects instead of its server: a port on the
/// decider's own loopback where nothing listens.
pub const NOWHERE: &str = "127.0.0.1:9";

/// The priority of the test's own filter: the highest autobrr holds.
const FIRST: i64 = i32::MAX as i64;

/// The lists a filter is stored with, each sent empty where the operator's filter holds
/// none, as autobrr takes a filter whole.
pub(super) const LISTS: [&str; 17] = [
    "announce_types",
    "origins",
    "except_origins",
    "resolutions",
    "codecs",
    "sources",
    "containers",
    "match_hdr",
    "except_hdr",
    "match_other",
    "except_other",
    "match_release_types",
    "formats",
    "quality",
    "media",
    "match_language",
    "except_language",
];

/// One of the operator's filters, as the decider holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    /// Its name.
    pub name: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// The identifiers of the indexers it is held against.
    pub identifiers: Vec<String>,
}

/// What the decider holds, and the operator's configuration it was mirrored from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirrored {
    /// A digest of what it was mirrored from.
    pub from: String,
    /// Each filter, the order autobrr holds a line against them in, by its place.
    pub filters: Vec<Mirror>,
    /// Each network the decider holds, by its id there, and the server it names.
    pub networks: Vec<(i64, String)>,
}

/// The operator's configuration, as read from autobrr.
#[derive(Debug, Clone)]
pub struct Operator {
    /// Each indexer.
    pub indexers: Vec<Indexer>,
    /// Each network.
    pub networks: Vec<Network>,
    /// Each filter, whole, beside what the adapter reads of it.
    pub filters: Vec<(Filter, Value)>,
}

impl Operator {
    /// Read from `live`.
    ///
    /// # Errors
    ///
    /// [`Failure`] where autobrr does not answer or answers unreadably.
    pub async fn read(live: &Api) -> Result<Self, Failure> {
        let indexers: Vec<Indexer> = live.get("/api/indexer").await?;
        let networks: Vec<Network> = live.get("/api/irc").await?;
        let listed: Vec<super::wire::Listed> = live.get("/api/filters").await?;
        let mut filters = Vec::with_capacity(listed.len());
        for one in &listed {
            let whole: Value = live.get(&format!("/api/filters/{}", one.id)).await?;
            let read: Filter = serde_json::from_value(whole.clone()).map_err(|why| {
                live.refused(&format!("its filter {} is not read: {why}", one.name))
            })?;
            filters.push((read, whole));
        }
        filters.sort_by_key(|(filter, _)| std::cmp::Reverse(filter.priority));
        Ok(Self {
            indexers,
            networks,
            filters,
        })
    }

    /// A digest of everything the mirror holds of it, calling back to `hook`.
    #[must_use]
    pub fn digest(&self, hook: &str) -> String {
        let indexers: Vec<Value> = self
            .indexers
            .iter()
            .map(|indexer| {
                json!([
                    indexer.identifier,
                    indexer.name,
                    indexer.enabled,
                    indexer.implementation,
                    indexer.base_url,
                    indexer
                        .settings
                        .iter()
                        .map(|setting| &setting.name)
                        .collect::<Vec<_>>(),
                ])
            })
            .collect();
        let networks: Vec<Value> = self
            .networks
            .iter()
            .map(|network| {
                json!([
                    network.name,
                    network.server,
                    network.port,
                    network.tls,
                    network.nick,
                    network.bot_mode,
                    network
                        .channels
                        .iter()
                        .map(|channel| (&channel.name, channel.enabled))
                        .collect::<Vec<_>>(),
                ])
            })
            .collect();
        let filters: Vec<Value> = self
            .filters
            .iter()
            .map(|(_, whole)| without(whole, &["downloads", "created_at", "updated_at"]))
            .collect();
        let held = json!([hook, indexers, networks, filters]).to_string();
        super::hex::hex(&Sha256::digest(held.as_bytes()))
    }
}

/// `whole` without the fields `left_out`.
fn without(whole: &Value, left_out: &[&str]) -> Value {
    let mut kept = whole.as_object().cloned().unwrap_or_default();
    for field in left_out {
        kept.remove(*field);
    }
    Value::Object(kept)
}

/// The webhook action each filter the decider holds runs, calling back to `hook` with its
/// place appended.
#[must_use]
pub fn hook_action(hook: &str, place: usize) -> Value {
    json!({
        "name": "lemonfiber",
        "type": "WEBHOOK",
        "enabled": true,
        "webhook_host": format!("{hook}/{place}"),
        "webhook_method": "POST",
        "webhook_type": "JSON",
        "webhook_data": "{}",
    })
}

/// The filter `named` as autobrr takes a new one: every list a filter is stored with sent,
/// as autobrr refuses one without them.
#[must_use]
pub fn new_filter(named: &str, enabled: bool, priority: i64) -> Map<String, Value> {
    let mut filter: Map<String, Value> = LISTS
        .iter()
        .map(|list| ((*list).to_owned(), json!([])))
        .collect();
    filter.insert("name".to_owned(), json!(named));
    filter.insert("enabled".to_owned(), json!(enabled));
    filter.insert("priority".to_owned(), json!(priority));
    filter
}

/// Make the filter `new` in `decider`: its id there.
pub(super) async fn made(decider: &Api, new: Map<String, Value>) -> Result<i64, Failure> {
    let made: Value = decider
        .ask(Method::Post, "/api/filters", &Value::Object(new))
        .await?;
    made.get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| decider.refused("it made a filter and did not say its id"))
}

/// What a test holds a line against in the decider.
#[derive(Debug, Clone, Copy)]
pub struct Test<'a> {
    /// The identifier of the indexer the line is announced on.
    pub identifier: &'a str,
    /// The release it wants, as autobrr matches one.
    pub wanted: &'a str,
    /// Where the decider calls back.
    pub hook: &'a str,
    /// The place it calls back with.
    pub place: usize,
}

/// Put the test's own filter in `decider`, held against a line before every other: its id
/// there.
///
/// # Errors
///
/// [`Failure`] where the decider does not answer or refuses.
pub async fn put_test(decider: &Api, test: &Test<'_>) -> Result<i64, Failure> {
    let indexers: Vec<Indexer> = decider.get("/api/indexer").await?;
    let against: Vec<Value> = indexers
        .iter()
        .filter(|indexer| indexer.identifier == test.identifier)
        .map(|indexer| {
            json!({ "id": indexer.id, "identifier": indexer.identifier, "name": indexer.name })
        })
        .collect();
    let new = new_filter(TEST_FILTER, true, FIRST);
    let id = made(decider, new.clone()).await?;
    let mut whole = new;
    whole.insert("match_releases".to_owned(), json!(test.wanted));
    decider
        .tell(
            Method::Put,
            &format!("/api/filters/{id}"),
            Some(&mirrored_filter(
                &Value::Object(whole),
                id,
                against,
                test.hook,
                test.place,
            )),
        )
        .await?;
    Ok(id)
}

/// The operator's filter `whole`, as the decider holds it: stored as `id`, held against
/// `indexers`, its actions one call back to `hook` naming its `place`.
#[must_use]
pub fn mirrored_filter(
    whole: &Value,
    id: i64,
    indexers: Vec<Value>,
    hook: &str,
    place: usize,
) -> Value {
    let mut filter: Map<String, Value> =
        without(whole, &["downloads", "notifications", "external"])
            .as_object()
            .cloned()
            .unwrap_or_default();
    for list in LISTS {
        let empty = filter.get(list).is_none_or(Value::is_null);
        if empty {
            filter.insert(list.to_owned(), json!([]));
        }
    }
    filter.insert("id".to_owned(), json!(id));
    filter.insert("indexers".to_owned(), Value::Array(indexers));
    filter.insert("actions".to_owned(), json!([hook_action(hook, place)]));
    filter.insert("external".to_owned(), json!([]));
    filter.insert("max_downloads".to_owned(), json!(0));
    filter.insert("max_downloads_unit".to_owned(), json!(""));
    filter.insert("delay".to_owned(), json!(0));
    filter.insert("smart_episode".to_owned(), json!(false));
    filter.insert("release_profile_duplicate_id".to_owned(), json!(0));
    filter.insert("release_profile_duplicate".to_owned(), Value::Null);
    Value::Object(filter)
}

/// The operator's indexer `indexer`, as the decider holds it: each setting a stand-in.
#[must_use]
pub fn mirrored_indexer(indexer: &Indexer) -> Value {
    let settings: Map<String, Value> = indexer
        .settings
        .iter()
        .map(|setting| (setting.name.clone(), json!(STAND_IN)))
        .collect();
    json!({
        "name": indexer.name,
        "identifier": indexer.identifier,
        "implementation": indexer.implementation,
        "enabled": indexer.enabled,
        "base_url": indexer.base_url,
        "settings": settings,
    })
}

/// The operator's network `network`, as the decider holds it: enabled under its server,
/// connecting nowhere, and holding a stand-in nick and no password, account or invite
/// command.
#[must_use]
pub fn mirrored_network(network: &Network) -> Value {
    let channels: Vec<Value> = network
        .channels
        .iter()
        .map(|channel| {
            json!({
                "id": 0,
                "enabled": channel.enabled,
                "name": channel.name,
                "password": "",
                "detached": false,
                "monitoring": false,
            })
        })
        .collect();
    json!({
        "name": network.name,
        "enabled": true,
        "server": network.server,
        "port": network.port,
        "tls": network.tls,
        "tls_skip_verify": false,
        "nick": STAND_IN,
        "pass": "",
        "auth": { "mechanism": "NONE" },
        "invite_command": "",
        "use_bouncer": true,
        "bouncer_addr": NOWHERE,
        "bot_mode": network.bot_mode,
        "use_proxy": false,
        "channels": channels,
    })
}

/// Put `operator`'s configuration into `decider`, each filter calling back to `hook`,
/// replacing whatever it held.
///
/// # Errors
///
/// [`Failure`] where the decider does not answer or refuses.
pub async fn mirror(decider: &Api, operator: &Operator, hook: &str) -> Result<Mirrored, Failure> {
    let held: Vec<super::wire::Listed> = decider.get("/api/filters").await?;
    for filter in &held {
        decider
            .tell(Method::Delete, &format!("/api/filters/{}", filter.id), None)
            .await?;
    }
    let networks: Vec<Network> = decider.get("/api/irc").await?;
    for network in &networks {
        decider
            .tell(
                Method::Delete,
                &format!("/api/irc/network/{}", network.id),
                None,
            )
            .await?;
    }
    let indexers: Vec<Indexer> = decider.get("/api/indexer").await?;
    for indexer in &indexers {
        decider
            .tell(
                Method::Delete,
                &format!("/api/indexer/{}", indexer.id),
                None,
            )
            .await?;
    }
    let mut stored: Vec<(String, Value)> = Vec::new();
    for indexer in &operator.indexers {
        let made: Value = decider
            .ask(Method::Post, "/api/indexer", &mirrored_indexer(indexer))
            .await?;
        stored.push((
            indexer.identifier.clone(),
            json!({ "id": made.get("id"), "identifier": indexer.identifier, "name": indexer.name }),
        ));
    }
    for network in &operator.networks {
        decider
            .tell(Method::Post, "/api/irc", Some(&mirrored_network(network)))
            .await?;
    }
    let mut filters = Vec::with_capacity(operator.filters.len());
    for (place, (filter, whole)) in operator.filters.iter().enumerate() {
        let new = new_filter(&filter.name, filter.enabled, filter.priority);
        let id = made(decider, new).await?;
        let identifiers: Vec<String> = filter
            .indexers
            .iter()
            .map(|indexer| indexer.identifier.clone())
            .collect();
        let held_against: Vec<Value> = stored
            .iter()
            .filter(|(identifier, _)| identifiers.contains(identifier))
            .map(|(_, indexer)| indexer.clone())
            .collect();
        decider
            .tell(
                Method::Put,
                &format!("/api/filters/{id}"),
                Some(&mirrored_filter(whole, id, held_against, hook, place)),
            )
            .await?;
        filters.push(Mirror {
            name: filter.name.clone(),
            enabled: filter.enabled,
            identifiers,
        });
    }
    let networks: Vec<Network> = decider.get("/api/irc").await?;
    Ok(Mirrored {
        from: operator.digest(hook),
        filters,
        networks: networks
            .into_iter()
            .map(|network| (network.id, network.server))
            .collect(),
    })
}

/// The decider's network `tracker` announces on, by its id there.
#[must_use]
pub fn network_of(mirrored: &Mirrored, tracker: &Tracker) -> Option<i64> {
    mirrored
        .networks
        .iter()
        .find(|(_, server)| server.eq_ignore_ascii_case(&tracker.server))
        .map(|(id, _)| *id)
}

#[cfg(test)]
mod tests;
