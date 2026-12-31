//! The filters lemonfiber keeps, held in autobrr: made, written over, switched and removed by
//! the adapter alone, each asking it before a grab.
//!
//! The adapter keeps which of autobrr's filters it made, by the id the core gave each, and
//! touches no other but to switch one on or off where the core asks that by its id. A filter
//! is on only once it reads back whole as it was written, so one made half way grabs nothing,
//! and its cap is held before anything of it is written.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    AnnounceChoices, AnnounceFilter, ChoiceDestination, Failure, FilterSettled, HandedFilter,
    HandedFilters, OriginalStanding, OriginalSwitch, SettledFilter,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::api::Api;
use super::counted::{self, Logged};
use super::kept::Kept;
use super::known::{self, Tracker};
use super::wire::{Downloader, Filter, Indexer, Listed};
use super::{instant, limits, mirror, released, rules, token, window, Autobrr};

/// What autobrr answers of a filter it does not hold.
const GONE: u16 = 404;

/// The most characters of an id lemonfiber gives a filter.
const LONGEST_ID: usize = 64;

/// One of autobrr's filters, whole.
type Whole = Map<String, Value>;

/// A filter the adapter made, or is making.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// autobrr's own id for it, none until it is made.
    #[serde(default)]
    pub held: Option<i64>,
    /// The filter as the core last gave it, none where it is to be removed.
    #[serde(default)]
    pub wanted: Option<HandedFilter>,
    /// Whether the adapter put it back since the core last asked.
    #[serde(default)]
    pub put_back: bool,
}

/// What a filter is written with: what autobrr holds and where it asks.
struct With {
    trackers: Vec<Tracker>,
    indexers: Vec<Indexer>,
    downloaders: Vec<Downloader>,
    asks: String,
}

impl With {
    /// The indexers `given` is held against, and the delivery to its destination.
    ///
    /// # Errors
    ///
    /// Which of them autobrr does not hold.
    fn of(&self, given: &HandedFilter) -> Result<(Vec<Value>, Value), String> {
        let mut against = Vec::new();
        for named in &given.trackers {
            let tracker = self.trackers.iter().find(|tracker| tracker.name == *named);
            let indexer = tracker.and_then(|tracker| {
                let mut indexers = self.indexers.iter();
                indexers.find(|indexer| indexer.identifier == tracker.identifier)
            });
            let indexer =
                indexer.ok_or_else(|| format!("autobrr holds no tracker named {named}"))?;
            against.push(json!({
                "id": indexer.id, "identifier": indexer.identifier, "name": indexer.name,
            }));
        }
        let mut downloaders = self.downloaders.iter();
        let destination = downloaders
            .find(|downloader| downloader.name == given.destination)
            .ok_or_else(|| {
                format!(
                    "autobrr was handed no destination named {}",
                    given.destination
                )
            })?;
        Ok((against, rules::delivering(destination)))
    }

    /// `given` as autobrr is to hold it, on where `enabled`.
    ///
    /// # Errors
    ///
    /// As [`Self::of`], or an id no address can carry.
    fn written(&self, given: &HandedFilter, enabled: bool) -> Result<Whole, String> {
        if !carried(&given.id) {
            return Err(format!("{:?} is no id of a filter", given.id));
        }
        let (indexers, action) = self.of(given)?;
        let asks = format!("{}/{}", self.asks, given.id);
        Ok(rules::written(given, enabled, &indexers, &action, &asks))
    }
}

/// Whether `id` is one an address carries as it is.
fn carried(id: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    !id.is_empty() && id.len() <= LONGEST_ID && id.chars().all(plain)
}

/// What a filter is named until it is written whole, by which one whose making was cut off is
/// found again.
fn making(id: &str) -> String {
    format!("{} {id}", rules::NAMED)
}

/// autobrr's log of what each filter lemonfiber made matched, which its cap is counted anew
/// from.
pub(super) struct Matched {
    pub(super) live: Arc<Api>,
    pub(super) kept: Kept,
}

#[async_trait]
impl limits::Log for Matched {
    async fn matched(&self, filter: &str, since: i64) -> Result<Vec<Logged>, Failure> {
        let kept = self.kept.read().await.map_err(|why| {
            self.live
                .refused(&format!("what the adapter keeps could not be read: {why}"))
        })?;
        let Some(held) = kept.filters.get(filter).and_then(|made| made.held) else {
            return Ok(Vec::new());
        };
        let releases = released::since(&self.live, since).await?;
        Ok(counted::logged(&releases, held))
    }
}

impl Autobrr {
    /// The caps of the filters lemonfiber made.
    #[must_use]
    pub fn limits(&self) -> Arc<limits::Limits> {
        Arc::clone(&self.limits)
    }

    /// What every filter is written with now.
    async fn with(&self) -> Result<With, Failure> {
        let token = token::held(&self.configuration, limits::TOKEN).ok_or_else(|| {
            self.live
                .refused("the token a filter asks the adapter with is not written")
        })?;
        let indexers: Vec<Indexer> = self.live.get("/api/indexer").await?;
        let given = self.what_is_kept().await?.destinations;
        let mut downloaders = self.downloaders().await?;
        downloaders.retain(|downloader| given.contains_key(&downloader.name));
        Ok(With {
            trackers: known::trackers(&indexers),
            indexers,
            downloaders,
            asks: format!("{}{}/{token}", self.reached_at, limits::PATH),
        })
    }

    /// What a filter can be made of.
    pub(super) async fn what_a_filter_is_made_of(&self) -> Result<AnnounceChoices, Failure> {
        let with = self.with().await?;
        let known = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
        Ok(AnnounceChoices {
            trackers: with.trackers.into_iter().map(|one| one.name).collect(),
            destinations: with
                .downloaders
                .into_iter()
                .map(|one| ChoiceDestination {
                    curates: super::destinations::curates(&one.kind),
                    name: one.name,
                })
                .collect(),
            resolutions: known(&rules::RESOLUTIONS),
            sources: known(&rules::SOURCES),
            codecs: known(&rules::CODECS),
        })
    }

    /// The filter autobrr holds as `id`, whole, or none where it holds none.
    async fn whole(&self, id: i64) -> Result<Option<Whole>, Failure> {
        let path = format!("/api/filters/{id}");
        let answer = self.live.answered(Method::Get, &path, &Value::Null).await?;
        if answer.status == GONE {
            return Ok(None);
        }
        serde_json::from_str(&answer.body)
            .ok()
            .filter(|_| answer.is_success())
            .map(Some)
            .ok_or_else(|| {
                let said = format!("it answered {} for the filter {id}", answer.status);
                self.live.refused(&said)
            })
    }

    /// Switch the filter autobrr holds as `id` on where `enabled`, and off otherwise, changing
    /// nothing else of it.
    async fn switched(&self, id: i64, enabled: bool) -> Result<(), Failure> {
        let path = format!("/api/filters/{id}/enabled");
        let switch = json!({ "enabled": enabled });
        self.live.tell(Method::Put, &path, Some(&switch)).await
    }

    /// Hold exactly the filters `given` names of those the adapter made.
    pub(super) async fn filters_held(
        &self,
        given: &HandedFilters,
    ) -> Result<Vec<SettledFilter>, Failure> {
        let _keeping = self.keeping.lock().await;
        let with = self.with().await?;
        let mut kept = self.what_is_kept().await?;
        self.recognised(&mut kept.filters).await?;
        for made in kept.filters.values_mut() {
            made.wanted = None;
        }
        for one in &given.filters {
            kept.filters.entry(one.id.clone()).or_default().wanted = Some(one.clone());
        }
        if given.dry_run {
            return self.would_settle(&with, &kept.filters).await;
        }
        self.keep(&kept).await?;
        self.settled(&with, true).await
    }

    /// Take into `made` each filter autobrr holds that asks the adapter before a grab and that is
    /// not known there as made: one from before what the adapter keeps was put back or lost.
    async fn recognised(&self, made: &mut BTreeMap<String, Made>) -> Result<(), Failure> {
        let limits = format!("{}{}", self.reached_at, limits::PATH);
        let listed: Vec<Listed> = self.live.get("/api/filters").await?;
        for one in listed {
            if made.values().any(|known| known.held == Some(one.id)) {
                continue;
            }
            let whole = self.whole(one.id).await?.unwrap_or_default();
            if let Some(id) = rules::asking_as(&whole, &limits).filter(|id| carried(id)) {
                let known = made.entry(id.to_owned()).or_default();
                known.held = known.held.or(Some(one.id));
            }
        }
        Ok(())
    }

    /// What settling each of `filters` would come to, changing nothing.
    async fn would_settle(
        &self,
        with: &With,
        filters: &BTreeMap<String, Made>,
    ) -> Result<Vec<SettledFilter>, Failure> {
        let mut settled = Vec::with_capacity(filters.len());
        for (id, made) in filters {
            let held = match made.held {
                Some(held) => self.whole(held).await?,
                None => None,
            };
            let came_to = match &made.wanted {
                None => FilterSettled::Removed,
                Some(wanted) => match (with.written(wanted, wanted.enabled), held) {
                    (Err(why), _) => FilterSettled::Refused { why },
                    (Ok(_), None) => FilterSettled::Made,
                    (Ok(written), Some(held)) if rules::as_written(&held, &written, &[]) => {
                        FilterSettled::Unchanged
                    }
                    (Ok(_), Some(_)) => FilterSettled::PutBack,
                },
            };
            settled.push(SettledFilter {
                id: id.clone(),
                came_to,
            });
        }
        Ok(settled)
    }

    /// Settle autobrr on every filter kept as wanted, their caps held first: what became of
    /// each. What the adapter put back by itself since the core last `asked` is said once.
    async fn settled(&self, with: &With, asked: bool) -> Result<Vec<SettledFilter>, Failure> {
        let kept = self.what_is_kept().await?;
        let caps = kept
            .filters
            .iter()
            .filter_map(|(id, made)| Some((id.clone(), rules::counted(made.wanted.as_ref()?.cap))))
            .collect();
        self.limits
            .hold(&caps)
            .await
            .map_err(|why| self.unkept(&why))?;
        let mut settled = Vec::with_capacity(kept.filters.len());
        for (id, made) in kept.filters {
            let put_back = made.put_back;
            let mut came_to = self
                .settle(with, &id, made)
                .await
                .unwrap_or_else(|failure| FilterSettled::Refused {
                    why: failure.to_string(),
                });
            let mut now = self.what_is_kept().await?;
            if let Some(made) = now.filters.get_mut(&id) {
                let again = matches!(came_to, FilterSettled::PutBack | FilterSettled::Made);
                made.put_back = !asked && (put_back || again);
                self.keep(&now).await?;
            }
            if asked && put_back && came_to == FilterSettled::Unchanged {
                came_to = FilterSettled::PutBack;
            }
            settled.push(SettledFilter { id, came_to });
        }
        Ok(settled)
    }

    /// Settle the one filter `id`, kept as `made`.
    async fn settle(&self, with: &With, id: &str, made: Made) -> Result<FilterSettled, Failure> {
        let held = match made.held {
            Some(held) => self.whole(held).await?.map(|whole| (held, whole)),
            None => None,
        };
        let Some(wanted) = made.wanted else {
            if let Some((held, _)) = held {
                let path = format!("/api/filters/{held}");
                self.live.tell(Method::Delete, &path, None).await?;
            } else if made.held.is_none() {
                self.unfinished_removed(id).await?;
            }
            let mut kept = self.what_is_kept().await?;
            kept.filters.remove(id);
            self.keep(&kept).await?;
            return Ok(FilterSettled::Removed);
        };
        let written = match with.written(&wanted, wanted.enabled) {
            Ok(written) => written,
            Err(why) => {
                if let Some((held, _)) = held {
                    self.switched(held, false).await?;
                }
                return Ok(FilterSettled::Refused { why });
            }
        };
        let (id, whole, came_to) = match held {
            Some((_, whole)) if rules::as_written(&whole, &written, &[]) => {
                return Ok(FilterSettled::Unchanged)
            }
            Some((held, whole)) => (held, whole, FilterSettled::PutBack),
            None => {
                let held = self.made(id).await?;
                (held, Whole::new(), FilterSettled::Made)
            }
        };
        if !rules::as_written(&whole, &written, &["enabled"]) {
            self.written_whole(id, &whole, &written).await?;
        }
        self.switched(id, wanted.enabled).await?;
        Ok(came_to)
    }

    /// Write `written` whole over the filter autobrr holds as `id`, off, its one action in
    /// place of every one `whole` holds, and read it back.
    async fn written_whole(&self, id: i64, whole: &Whole, written: &Whole) -> Result<(), Failure> {
        let mut off = written.clone();
        off.insert("id".to_owned(), json!(id));
        off.insert("enabled".to_owned(), json!(false));
        let actions = whole.get("actions").and_then(Value::as_array);
        let mut others = actions
            .into_iter()
            .flatten()
            .filter_map(|action| action.get("id").and_then(Value::as_i64));
        let own = off
            .get_mut("actions")
            .and_then(Value::as_array_mut)
            .and_then(|actions| actions.first_mut())
            .and_then(Value::as_object_mut);
        if let (Some(first), Some(own)) = (others.next(), own) {
            own.insert("id".to_owned(), json!(first));
        }
        let path = format!("/api/filters/{id}");
        let others: Vec<i64> = others.collect();
        self.live
            .tell(Method::Put, &path, Some(&Value::Object(off.clone())))
            .await?;
        for other in others {
            let path = format!("/api/actions/{other}");
            self.live.tell(Method::Delete, &path, None).await?;
        }
        let held = self.whole(id).await?.unwrap_or_default();
        if rules::as_written(&held, &off, &[]) {
            return Ok(());
        }
        Err(self
            .live
            .refused("it does not hold the filter as it was written, so it is left off"))
    }

    /// The filter whose making as `id` was cut off, by autobrr's id for it.
    async fn unfinished(&self, id: &str) -> Result<Option<i64>, Failure> {
        let listed: Vec<Listed> = self.live.get("/api/filters").await?;
        let named = making(id);
        Ok(listed
            .into_iter()
            .find(|one| one.name == named)
            .map(|one| one.id))
    }

    /// Remove the filter whose making as `id` was cut off, where there is one.
    async fn unfinished_removed(&self, id: &str) -> Result<(), Failure> {
        match self.unfinished(id).await? {
            Some(held) => {
                let path = format!("/api/filters/{held}");
                self.live.tell(Method::Delete, &path, None).await
            }
            None => Ok(()),
        }
    }

    /// A filter in autobrr for the one kept as `id`, off and holding nothing yet: one whose
    /// making was cut off, or a new one.
    async fn made(&self, id: &str) -> Result<i64, Failure> {
        let held = match self.unfinished(id).await? {
            Some(held) => held,
            None => mirror::made(&self.live, mirror::new_filter(&making(id), false, 0)).await?,
        };
        let mut kept = self.what_is_kept().await?;
        kept.filters.entry(id.to_owned()).or_default().held = Some(held);
        self.keep(&kept).await?;
        Ok(held)
    }

    /// Put back each filter lemonfiber made that autobrr no longer holds as it was written.
    ///
    /// # Errors
    ///
    /// [`Failure`] where autobrr does not answer, or saying which it did not take.
    pub async fn put_back(&self) -> Result<(), Failure> {
        let _keeping = self.keeping.lock().await;
        if self.what_is_kept().await?.filters.is_empty() {
            return Ok(());
        }
        let with = self.with().await?;
        let settled = self.settled(&with, false).await?;
        settled
            .into_iter()
            .find_map(|one| match one.came_to {
                FilterSettled::Refused { why } => Some(why),
                _ => None,
            })
            .map_or(Ok(()), |why| Err(self.live.refused(&why)))
    }

    /// Switch a filter somebody made in autobrr's own screen, changing nothing else of it: on
    /// only once the one made from it is gone.
    pub(super) async fn original_switched(
        &self,
        given: &OriginalSwitch,
    ) -> Result<OriginalStanding, Failure> {
        let gone = OriginalStanding {
            there: false,
            enabled: false,
        };
        let _keeping = self.keeping.lock().await;
        let Ok(id) = given.id.parse::<i64>() else {
            return Ok(gone);
        };
        let kept = self.what_is_kept().await?;
        if kept.filters.values().any(|made| made.held == Some(id)) {
            return Err(self.live.refused("lemonfiber made that filter itself"));
        }
        if given.enabled && kept.filters.contains_key(&given.made_into) {
            return Err(self
                .live
                .refused("the filter made from it is still there, so it stays off"));
        }
        let standing = |whole: Option<Whole>| {
            whole.map_or(gone, |whole| OriginalStanding {
                there: true,
                enabled: whole.get("enabled") == Some(&Value::Bool(true)),
            })
        };
        let now = standing(self.whole(id).await?);
        if !now.there || now.enabled == given.enabled {
            return Ok(now);
        }
        self.switched(id, given.enabled).await?;
        Ok(standing(self.whole(id).await?))
    }

    /// Each filter the live instance holds, as the contract answers it.
    pub(super) async fn filters_read(&self) -> Result<Vec<AnnounceFilter>, Failure> {
        let listed: Vec<Listed> = self.live.get("/api/filters").await?;
        let mut wholes: Vec<Whole> = Vec::with_capacity(listed.len());
        for one in listed {
            wholes.extend(self.whole(one.id).await?);
        }
        let filters: Vec<Filter> = wholes
            .iter()
            .map(|whole| serde_json::from_value(Value::Object(whole.clone())))
            .collect::<Result<_, _>>()
            .map_err(|why| self.live.refused(&format!("a filter is not read: {why}")))?;
        let now = instant::now();
        let windows: Vec<_> = filters
            .iter()
            .map(|filter| window::of(filter, now, 0))
            .collect();
        let releases = self.releases_for(&filters, &windows).await?;
        let downloaders = self.downloaders().await?;
        let indexers: Vec<Indexer> = self.live.get("/api/indexer").await?;
        let kept = self.what_is_kept().await?;
        let named = |identifier: &str| {
            let mut indexers = indexers.iter();
            indexers
                .find(|indexer| indexer.identifier == identifier)
                .map(|indexer| indexer.name.clone())
        };
        let made_as = |id: i64| {
            let mut made = kept.filters.iter();
            made.find(|(_, made)| made.held == Some(id))
                .map(|(given, _)| given.clone())
        };
        let mut read = released::filters(&filters, &releases, &downloaders, now);
        for ((one, filter), whole) in read.iter_mut().zip(&filters).zip(&wholes) {
            one.set = Some(rules::set(whole, made_as(filter.id), &named));
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests;
