//! The places a filter's cap holds, and those given out: one for each release the adapter
//! let the filter grab inside the window, given back only where autobrr's log says the
//! destination turned that release down.

use serde::{Deserialize, Serialize};

use super::instant;
use super::wire::Release;

/// What autobrr says of an action whose destination turned the release down.
pub const REFUSED: &str = "PUSH_REJECTED";

/// A filter's cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cap {
    /// The most grabs inside the window.
    pub grabs: u32,
    /// The window, the last so many seconds.
    pub window: u32,
}

impl Cap {
    /// The instant the window reaches back to at `now`.
    #[must_use]
    pub fn since(self, now: i64) -> i64 {
        now - i64::from(self.window)
    }
}

/// A release a filter matched, as autobrr's log holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    /// Its id in the log.
    pub id: i64,
    /// Its name.
    pub release: String,
    /// When the filter's action last said something of it, in whole Unix seconds.
    pub at: i64,
    /// Whether the destination turned it down.
    pub refused: bool,
}

/// One place given out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    /// The release it was given to.
    release: String,
    /// When, in whole Unix seconds.
    at: i64,
}

/// A refusal of the log already answered for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Settled {
    /// The release's id in the log.
    id: i64,
    /// When it was refused, in whole Unix seconds.
    at: i64,
}

/// The places of one filter given out inside its window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    places: Vec<Place>,
    settled: Vec<Settled>,
}

impl Counted {
    /// The places `logged` says are taken, where none were kept: one for each release the
    /// destination did not turn down.
    #[must_use]
    pub fn anew(logged: &[Logged]) -> Self {
        let mut counted = Self::default();
        for one in logged {
            if one.refused {
                counted.settled.push(Settled {
                    id: one.id,
                    at: one.at,
                });
            } else {
                counted.places.push(Place {
                    release: one.release.clone(),
                    at: one.at,
                });
            }
        }
        counted
    }

    /// Forget what fell out of `cap`'s window at `now`.
    pub fn expire(&mut self, cap: Cap, now: i64) {
        let since = cap.since(now);
        self.places.retain(|place| place.at > since);
        self.settled.retain(|settled| settled.at > since);
    }

    /// Whether `cap` has a place left.
    #[must_use]
    pub fn has_room(&self, cap: Cap) -> bool {
        self.places.len() < usize::try_from(cap.grabs).unwrap_or(usize::MAX)
    }

    /// How many places are given out.
    #[must_use]
    pub const fn taken(&self) -> usize {
        self.places.len()
    }

    /// Give `release` a place at `now`.
    pub fn give(&mut self, release: &str, now: i64) {
        self.places.push(Place {
            release: release.to_owned(),
            at: now,
        });
    }

    /// Take back the place of each release `logged` says its destination turned down since
    /// it was given one, each refusal taking back one place at most and only once.
    pub fn take_back(&mut self, logged: &[Logged]) {
        for one in logged.iter().filter(|one| one.refused) {
            if self.settled.iter().any(|settled| settled.id == one.id) {
                continue;
            }
            self.settled.push(Settled {
                id: one.id,
                at: one.at,
            });
            if let Some(at) = self
                .places
                .iter()
                .position(|place| place.release == one.release && place.at <= one.at)
            {
                self.places.remove(at);
            }
        }
    }
}

/// What `releases` says of each release the filter autobrr holds as `filter` matched. One
/// is refused only where every action of the filter's was: a delivery that failed, or that
/// nothing was recorded of yet, may still have reached its destination.
#[must_use]
pub fn logged(releases: &[Release], filter: i64) -> Vec<Logged> {
    releases
        .iter()
        .filter_map(|release| {
            let actions: Vec<_> = release
                .action_status
                .iter()
                .filter(|action| action.filter_id == filter)
                .collect();
            let at = actions
                .iter()
                .filter_map(|action| instant::seconds(&action.timestamp))
                .max()?;
            Some(Logged {
                id: release.id,
                release: release.name.clone(),
                at,
                refused: actions.iter().all(|action| action.status == REFUSED),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
