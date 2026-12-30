//! What autobrr's release log says of each filter: the grabs inside its window, the last
//! release it matched, and each match whose destination did not take it.
//!
//! autobrr answers no filter's grab count over its API, so the adapter counts them from
//! the log as autobrr does: each release whose action for the filter was pushed or is
//! pending, inside the filter's window. The log is read newest first, a page at a time,
//! no further than every window and every filter's last match need and never past
//! [`MOST`] releases.

use std::collections::BTreeSet;

use lemonfiber_ports::service::{AnnounceFilter, Failure, HeldBecause, HeldMatch};

use super::api::Api;
use super::instant;
use super::scrub::scrubbed;
use super::window::{self, Window, COUNTED};
use super::wire::{Downloader, Filter, Release, Releases};

/// The releases one page of the log is asked with.
pub const PAGE: usize = 500;

/// The most releases the log is read back.
pub const MOST: usize = 10_000;

/// What autobrr says of a release a filter matched.
pub const APPROVED: &str = "FILTER_APPROVED";

/// What autobrr says of an action whose destination did not take the release.
pub const PUSH_ERROR: &str = "PUSH_ERROR";

/// What autobrr says of an action whose destination took the release.
const PUSH_APPROVED: &str = "PUSH_APPROVED";

/// Whether the log read so far, `releases`, oldest last, reaches back far enough for
/// `filters` with their `windows`.
#[must_use]
pub fn reaches_back(releases: &[Release], filters: &[Filter], windows: &[Option<Window>]) -> bool {
    let Some(oldest) = releases
        .last()
        .and_then(|release| instant::seconds(&release.timestamp))
    else {
        return false;
    };
    let windows_held = windows
        .iter()
        .flatten()
        .all(|window| window.start.is_some_and(|start| oldest < start));
    let matched_held = filters
        .iter()
        .all(|filter| releases.iter().any(|release| matched_by(release, filter)));
    windows_held && matched_held
}

/// The release log of `live`, newest first, as far back as `since`, in whole Unix seconds.
///
/// # Errors
///
/// [`Failure`] where it cannot be read whole that far back.
pub(super) async fn since(live: &Api, since: i64) -> Result<Vec<Release>, Failure> {
    let mut releases: Vec<Release> = Vec::new();
    let mut cursor = 0;
    loop {
        let path = format!("/api/release?limit={PAGE}&cursor={cursor}");
        let page: Releases = live.get(&path).await?;
        let full = page.data.len() >= PAGE && page.next_cursor > 0;
        let reached = page.data.last().is_some_and(|oldest| {
            instant::seconds(&oldest.timestamp).is_some_and(|oldest| oldest < since)
        });
        releases.extend(page.data);
        if !full || reached {
            return Ok(releases);
        }
        if releases.len() >= MOST {
            return Err(live.refused("its release log is too long to count a filter's grabs in"));
        }
        cursor = page.next_cursor;
    }
}

/// Whether `filter` matched `release`.
fn matched_by(release: &Release, filter: &Filter) -> bool {
    release.filter_status == APPROVED && release.filter == filter.name
}

/// The zone autobrr writes its instants in, as its newest action says, or UTC.
#[must_use]
pub fn zone(releases: &[Release]) -> i64 {
    releases
        .iter()
        .flat_map(|release| &release.action_status)
        .find_map(|action| instant::zone_of(&action.timestamp))
        .unwrap_or_default()
}

/// The grabs `filter` holds inside `window`, from `releases`.
#[must_use]
pub fn grabs(releases: &[Release], filter: &Filter, window: Option<Window>) -> u32 {
    let start = window.and_then(|window| window.start);
    let counted: BTreeSet<i64> = releases
        .iter()
        .flat_map(|release| {
            release
                .action_status
                .iter()
                .map(move |action| (release.id, action))
        })
        .filter(|(_, action)| {
            action.filter_id == filter.id && COUNTED.contains(&action.status.as_str())
        })
        .filter(|(_, action)| {
            start.is_none_or(|start| {
                instant::seconds(&action.timestamp).is_some_and(|at| at >= start)
            })
        })
        .map(|(id, _)| id)
        .collect();
    u32::try_from(counted.len()).unwrap_or(u32::MAX)
}

/// Each filter of `filters`, as the contract answers it, from `releases` at `now`, its
/// destination named by `downloaders`.
#[must_use]
pub fn filters(
    filters: &[Filter],
    releases: &[Release],
    downloaders: &[Downloader],
    now: i64,
) -> Vec<AnnounceFilter> {
    let zone = zone(releases);
    filters
        .iter()
        .map(|filter| {
            let window = window::of(filter, now, zone);
            let grabs = grabs(releases, filter, window);
            let cap = window::cap(filter, window);
            AnnounceFilter {
                name: filter.name.clone(),
                enabled: filter.enabled,
                destination: destination(filter, downloaders),
                cap,
                grabs,
                capped: cap.is_some_and(|cap| grabs >= cap.grabs),
                last_matched: releases
                    .iter()
                    .filter(|release| matched_by(release, filter))
                    .find_map(|release| instant::instant(&release.timestamp)),
                set: None,
            }
        })
        .collect()
}

/// The destination `filter` delivers to: the download client of its first enabled action
/// that has one, by the name autobrr holds it by, or that action's name.
#[must_use]
pub fn destination(filter: &Filter, downloaders: &[Downloader]) -> String {
    filter
        .actions
        .iter()
        .find(|action| action.enabled)
        .map(|action| {
            downloaders
                .iter()
                .find(|downloader| action.client_id != 0 && downloader.id == Some(action.client_id))
                .map_or_else(|| action.name.clone(), |downloader| downloader.name.clone())
        })
        .unwrap_or_default()
}

/// Each match held, from `releases`, newest first: each action whose destination did not
/// take its release, where no later run of the same action took it.
#[must_use]
pub fn held(releases: &[Release]) -> Vec<HeldMatch> {
    let taken: BTreeSet<(i64, i64)> = releases
        .iter()
        .flat_map(|release| {
            release
                .action_status
                .iter()
                .map(move |action| (release.id, action))
        })
        .filter(|(_, action)| action.status == PUSH_APPROVED)
        .map(|(id, action)| (id, action.action_id))
        .collect();
    releases
        .iter()
        .flat_map(|release| {
            release
                .action_status
                .iter()
                .map(move |action| (release, action))
        })
        .filter(|(release, action)| {
            action.status == PUSH_ERROR && !taken.contains(&(release.id, action.action_id))
        })
        .map(|(release, action)| HeldMatch {
            filter: if action.filter.is_empty() {
                release.filter.clone()
            } else {
                action.filter.clone()
            },
            release: release.name.clone(),
            because: HeldBecause::Unanswered {
                destination: if action.client.is_empty() {
                    action.action.clone()
                } else {
                    action.client.clone()
                },
                why: scrubbed(&action.rejections.join("; ")),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests;
