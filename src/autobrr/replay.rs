//! The decision on a replayed line, from what the decider called back and logged.
//!
//! autobrr holds a line against each enabled filter of its indexer, the highest priority
//! first, and stops at the first that catches it, so one line is caught by one filter at
//! most. A filter catching it calls back to the adapter; one refusing it is logged with
//! why. The decision is settled once a filter called back, once the line could not be
//! read, once every filter that holds the line's indexer refused it, or once the bound
//! passes, a line no filter called back for by then caught by none.

use std::time::Duration;

use lemonfiber_ports::service::{AnnounceDecision, AnnounceUncaught};

use super::log::Seen;
use super::mirror::Mirror;

/// The longest a replay waits for a filter to call back.
pub const BOUND: Duration = Duration::from_secs(10);

/// How often a replay looks again at what the decider called back and logged.
pub const LOOK_EVERY: Duration = Duration::from_millis(100);

/// What a replay is held against: the tracker it was announced on, and the one filter
/// asked about, or none for every filter.
#[derive(Debug, Clone, Copy)]
pub struct Against<'a> {
    /// The tracker's name.
    pub tracker: &'a str,
    /// The identifier of its indexer.
    pub identifier: &'a str,
    /// The one filter asked about.
    pub filter: Option<&'a str>,
}

/// The decision on a line, from the filters the decider holds, what it logged and the
/// places of the filters it called back for; none while it is not settled and the bound
/// has not passed.
#[must_use]
pub fn decided(
    filters: &[Mirror],
    seen: &[Seen],
    called: &[usize],
    against: Against<'_>,
    bound_passed: bool,
) -> Option<AnnounceDecision> {
    if let Some(caught) = called.first().and_then(|place| filters.get(*place)) {
        return Some(match against.filter {
            Some(asked) if asked != caught.name => AnnounceDecision::Uncaught {
                filters: vec![AnnounceUncaught {
                    filter: asked.to_owned(),
                    why: rejection(seen, asked)
                        .unwrap_or_else(|| format!("{} caught it first", caught.name)),
                }],
            },
            _ => AnnounceDecision::Caught {
                filter: caught.name.clone(),
            },
        });
    }
    if seen.contains(&Seen::Unparsed) {
        return Some(AnnounceDecision::Unparsed);
    }
    let silenced = seen
        .iter()
        .find(|one| matches!(one, Seen::NoFilters | Seen::Disabled));
    let every_refused = filters
        .iter()
        .filter(|filter| holds(filter, against.identifier))
        .all(|filter| rejection(seen, &filter.name).is_some());
    if silenced.is_none() && !every_refused && !bound_passed {
        return None;
    }
    let why = |filter: &Mirror| {
        rejection(seen, &filter.name).unwrap_or_else(|| {
            if !filter.enabled {
                "it is disabled".to_owned()
            } else if !holds(filter, against.identifier) {
                format!("it is not held against {}", against.tracker)
            } else if silenced == Some(&Seen::Disabled) {
                format!("{} is disabled", against.tracker)
            } else {
                format!("it did not call back within {} seconds", BOUND.as_secs())
            }
        })
    };
    let filters = filters
        .iter()
        .filter(|filter| against.filter.is_none_or(|asked| asked == filter.name))
        .map(|filter| AnnounceUncaught {
            filter: filter.name.clone(),
            why: why(filter),
        })
        .collect();
    Some(AnnounceDecision::Uncaught { filters })
}

/// Whether `filter` is enabled and held against the indexer `identifier` names.
fn holds(filter: &Mirror, identifier: &str) -> bool {
    filter.enabled
        && filter
            .identifiers
            .iter()
            .any(|held| held.eq_ignore_ascii_case(identifier))
}

/// Why `filter` refused the line, where the decider logged it.
fn rejection(seen: &[Seen], filter: &str) -> Option<String> {
    seen.iter().find_map(|one| match one {
        Seen::Rejected {
            filter: refused,
            why,
        } if refused == filter => Some(why.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
