//! A filter as lemonfiber gives it and as autobrr holds it, each read as the other.
//!
//! What autobrr is written holds only a filter's own fields, the one delivery to its
//! destination and the one call that asks the adapter before a grab. Every other setting a
//! filter of autobrr's can hold is one there is no field for: it is counted, never named, and
//! a filter lemonfiber made that holds one is written over.

use lemonfiber_ports::service::{AnnounceFilterSet, AnnounceWants, CapPer, HandedFilter, RuleCap};
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

use super::counted::Cap;
use super::limits::YES;
use super::mirror::LISTS;
use super::wire::Downloader;

/// The resolutions autobrr knows, as its own screen offers them.
pub const RESOLUTIONS: [&str; 6] = ["2160p", "1080p", "810p", "720p", "576p", "480p"];

/// The codecs autobrr knows, as its own screen offers them.
pub const CODECS: [&str; 10] = [
    "AV1", "AVC", "H.264", "H.265", "HEVC", "MPEG-2", "VC-1", "XviD", "x264", "x265",
];

/// The sources autobrr knows, as its own screen offers them.
pub const SOURCES: [&str; 22] = [
    "AHDTV",
    "BD5",
    "BD9",
    "BDRip",
    "BDr",
    "BRRip",
    "BluRay",
    "CAM",
    "DVDR",
    "DVDRip",
    "DVDScr",
    "HDCAM",
    "HDDVD",
    "HDDVDRip",
    "HDTS",
    "HDTV",
    "Mixed",
    "SiteRip",
    "UHD.BluRay",
    "WEB",
    "WEB-DL",
    "WEBRip",
];

/// What the one action and the one call of a filter lemonfiber made are named.
pub const NAMED: &str = "lemonfiber";

/// What the call before a grab says: the release's name, which autobrr fills in.
const RELEASE: &str = "{{ .TorrentName }}";

/// What autobrr keeps several values of one setting apart by.
const APART: &str = ",";

/// What autobrr answers of a filter that is no setting of it.
const NO_SETTING: [&str; 7] = [
    "id",
    "created_at",
    "updated_at",
    "actions_count",
    "actions_enabled_count",
    "is_auto_updated",
    "downloads",
];

/// Every setting of a filter there is a field for, or that is read apart from the others.
const HAS_A_FIELD: [&str; 21] = [
    "name",
    "enabled",
    "priority",
    "indexers",
    "actions",
    "external",
    "notifications",
    "max_downloads",
    "max_downloads_unit",
    "max_downloads_period",
    "max_downloads_window_type",
    "match_releases",
    "except_releases",
    "shows",
    "years",
    "resolutions",
    "codecs",
    "sources",
    "match_release_groups",
    "except_release_groups",
    "match_categories",
];

/// The settings an action holds that name it and where it delivers.
const OF_AN_ACTION: [&str; 7] = [
    "id",
    "name",
    "type",
    "enabled",
    "client_id",
    "filter_id",
    "client",
];

/// The units autobrr writes a size in, with the bytes each stands for.
const UNITS: [(&str, u64); 10] = [
    ("", 1),
    ("b", 1),
    ("kb", 1_000),
    ("mb", 1_000_000),
    ("gb", 1_000_000_000),
    ("tb", 1_000_000_000_000),
    ("kib", 1 << 10),
    ("mib", 1 << 20),
    ("gib", 1 << 30),
    ("tib", 1 << 40),
];

/// The unit and the seconds of the window `per` counts over.
const fn window(per: CapPer) -> (&'static str, u32) {
    match per {
        CapPer::Hour => ("HOUR", 3_600),
        CapPer::Day => ("DAY", 86_400),
        CapPer::Week => ("WEEK", 604_800),
    }
}

/// `cap` as the adapter counts it.
#[must_use]
pub const fn counted(cap: RuleCap) -> Cap {
    Cap {
        grabs: cap.grabs,
        window: window(cap.per).1,
    }
}

/// `given` as autobrr takes it whole, held against `indexers`, delivering through `action`
/// and asking at `asks` before a grab; on where `enabled`.
#[must_use]
pub fn written(
    given: &HandedFilter,
    enabled: bool,
    indexers: &[Value],
    action: &Value,
    asks: &str,
) -> Map<String, Value> {
    let wants = &given.wants;
    let years: Vec<String> = wants.years.iter().map(ToString::to_string).collect();
    let size = |bytes: Option<u64>| bytes.map(|bytes| format!("{bytes} B")).unwrap_or_default();
    let mut filter: Map<String, Value> = LISTS
        .iter()
        .map(|list| ((*list).to_owned(), json!([])))
        .collect();
    let fields = json!({
        "name": given.name,
        "enabled": enabled,
        "priority": given.priority,
        "max_downloads": given.cap.grabs,
        "max_downloads_unit": window(given.cap.per).0,
        "max_downloads_period": 1,
        "max_downloads_window_type": "ROLLING",
        "match_releases": wants.words.join(APART),
        "except_releases": wants.without.join(APART),
        "shows": wants.titles.join(APART),
        "years": years.join(APART),
        "resolutions": wants.resolutions,
        "sources": wants.sources,
        "codecs": wants.codecs,
        "match_release_groups": wants.groups.join(APART),
        "except_release_groups": wants.without_groups.join(APART),
        "match_categories": wants.categories.join(APART),
        "min_size": size(wants.smallest),
        "max_size": size(wants.largest),
        "freeleech": wants.freeleech,
        "indexers": indexers,
        "actions": [action],
        "external": [asking(asks)],
        "notifications": [],
    });
    if let Value::Object(fields) = fields {
        filter.extend(fields);
    }
    filter
}

/// The one delivery of a filter lemonfiber made, to `downloader`.
#[must_use]
pub fn delivering(downloader: &Downloader) -> Value {
    json!({
        "name": NAMED,
        "type": downloader.kind,
        "enabled": true,
        "client_id": downloader.id.unwrap_or_default(),
    })
}

/// The one call of a filter lemonfiber made before a grab, to `asks`: anything but a yes, no
/// answer included, grabs nothing.
fn asking(asks: &str) -> Value {
    json!({
        "name": NAMED,
        "type": "WEBHOOK",
        "enabled": true,
        "webhook_host": asks,
        "webhook_method": "POST",
        "webhook_data": RELEASE,
        "webhook_expect_status": YES.as_u16(),
        "on_error": "REJECT",
    })
}

/// What autobrr's `whole` asks the adapter as before a grab, beneath `limits`, whatever token it
/// asks with; none where it does not ask the adapter.
pub fn asking_as<'a>(whole: &'a Map<String, Value>, limits: &str) -> Option<&'a str> {
    let calls = whole.get("external").and_then(Value::as_array)?;
    calls.iter().find_map(|call| {
        let asked = call.get("webhook_host").and_then(Value::as_str)?;
        let (_token, id) = asked
            .strip_prefix(limits)?
            .strip_prefix('/')?
            .split_once('/')?;
        Some(id)
    })
}

/// Whether `value` says nothing: what autobrr leaves out of an answer, or answers for a
/// setting nobody made.
fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(held) => !held,
        Value::Number(held) => held.as_f64() == Some(0.0),
        Value::String(held) => held.is_empty(),
        Value::Array(held) => held.is_empty(),
        Value::Object(held) => held.is_empty(),
    }
}

/// Whether `held` holds every field of `written` as written and says nothing in any other but
/// those `passed` over.
fn same(held: &Map<String, Value>, written: &Map<String, Value>, passed: &[&str]) -> bool {
    let one = |name: &String| {
        let (held, written) = (held.get(name), written.get(name));
        held == written || held.is_none_or(empty) && written.is_none_or(empty)
    };
    held.keys()
        .chain(written.keys())
        .filter(|name| !passed.contains(&name.as_str()))
        .all(one)
}

/// Each entry `whole` lists under `list`, as an object.
fn entries<'a>(whole: &'a Map<String, Value>, list: &str) -> Vec<&'a Map<String, Value>> {
    whole
        .get(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect()
}

/// The identifiers of the indexers `whole` is held against, in one order.
fn identifiers(whole: &Map<String, Value>) -> Vec<&str> {
    let mut identifiers: Vec<&str> = entries(whole, "indexers")
        .into_iter()
        .filter_map(|indexer| indexer.get("identifier").and_then(Value::as_str))
        .collect();
    identifiers.sort_unstable();
    identifiers
}

/// Whether autobrr's `held` is `written`, `but` for the settings named.
#[must_use]
pub fn as_written(held: &Map<String, Value>, written: &Map<String, Value>, but: &[&str]) -> bool {
    let one_each = |list: &str, passed: &[&str]| {
        let (held, written) = (entries(held, list), entries(written, list));
        held.len() == written.len()
            && held
                .iter()
                .zip(&written)
                .all(|(held, written)| same(held, written, passed))
    };
    let apart: Vec<&str> = NO_SETTING
        .into_iter()
        .chain(["indexers", "actions", "external"])
        .chain(but.iter().copied())
        .collect();
    same(held, written, &apart)
        && identifiers(held) == identifiers(written)
        && one_each("actions", &["id", "filter_id", "client"])
        && one_each("external", &["id", "index"])
}

/// `text`, a size as autobrr writes one, in bytes; none where it is none lemonfiber gives.
#[must_use]
pub fn bytes(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let digits = text
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(text.len());
    let (count, unit) = text.split_at(digits);
    let unit = unit.trim();
    let each = UNITS.iter().find(|(named, _)| *named == unit)?.1;
    count.parse::<u64>().ok()?.checked_mul(each)
}

/// What autobrr's `whole` asks of a release as far as there is a field for it, and how many
/// of its settings there is none for.
fn read(whole: &Map<String, Value>) -> (AnnounceWants, usize) {
    let mut beyond = 0;
    let text = |name: &str| whole.get(name).and_then(Value::as_str).unwrap_or_default();
    let split = |name: &str| -> Vec<String> {
        text(name)
            .split(APART)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let listed = |name: &str| -> Vec<String> {
        let values = whole.get(name).and_then(Value::as_array);
        let values = values.into_iter().flatten().filter_map(Value::as_str);
        values.map(str::to_owned).collect()
    };
    let named_years = split("years");
    let years: Vec<u16> = named_years
        .iter()
        .filter_map(|year| year.parse().ok())
        .collect();
    beyond += usize::from(years.len() != named_years.len());
    let mut size = |name: &str| {
        let size = bytes(text(name));
        beyond += usize::from(size.is_none() && !text(name).is_empty());
        size
    };
    let (smallest, largest) = (size("min_size"), size("max_size"));
    let wants = AnnounceWants {
        words: split("match_releases"),
        without: split("except_releases"),
        titles: split("shows"),
        years,
        resolutions: listed("resolutions"),
        sources: listed("sources"),
        codecs: listed("codecs"),
        groups: split("match_release_groups"),
        without_groups: split("except_release_groups"),
        smallest,
        largest,
        categories: split("match_categories"),
        freeleech: whole.get("freeleech") == Some(&Value::Bool(true)),
    };
    (wants, beyond)
}

/// How many settings `held` makes that are not among `known`.
fn unknown(held: &Map<String, Value>, known: &[&str]) -> usize {
    held.iter()
        .filter(|(name, value)| !known.contains(&name.as_str()) && !empty(value))
        .count()
}

/// How many settings of autobrr's `whole` there is no field for, beside those of what it asks
/// of a release: every setting without one, every action but the first and every setting of
/// that one, every check and every notification.
fn beyond(whole: &Map<String, Value>) -> usize {
    let known: Vec<&str> = NO_SETTING
        .into_iter()
        .chain(HAS_A_FIELD)
        .chain([
            "min_size",
            "max_size",
            "freeleech",
            "release_profile_duplicate_id",
        ])
        .collect();
    let actions = entries(whole, "actions");
    let first = actions.first();
    unknown(whole, &known)
        + first.map_or(0, |first| unknown(first, &OF_AN_ACTION))
        + actions.len().saturating_sub(1)
        + entries(whole, "external").len()
        + entries(whole, "notifications").len()
}

/// What autobrr holds `whole` as, `made_as` being the id lemonfiber gave it where it made it,
/// and `tracker` the name of the tracker an identifier names.
#[must_use]
pub fn set(
    whole: &Map<String, Value>,
    made_as: Option<String>,
    tracker: &dyn Fn(&str) -> Option<String>,
) -> AnnounceFilterSet {
    let (wants, unread) = read(whole);
    let beyond = if made_as.is_some() {
        0
    } else {
        unread + beyond(whole)
    };
    AnnounceFilterSet {
        id: whole.get("id").map(ToString::to_string).unwrap_or_default(),
        exact: made_as.is_some(),
        made_as,
        trackers: identifiers(whole)
            .into_iter()
            .map(|identifier| tracker(identifier).unwrap_or_else(|| identifier.to_owned()))
            .collect(),
        wants,
        priority: whole
            .get("priority")
            .and_then(Value::as_i64)
            .and_then(|priority| i32::try_from(priority).ok())
            .unwrap_or_default(),
        beyond: u32::try_from(beyond).unwrap_or(u32::MAX),
        revision: revision(whole),
    }
}

/// What `whole` is named as it stands by: a digest of every setting it holds.
fn revision(whole: &Map<String, Value>) -> String {
    let settings: Map<String, Value> = whole
        .iter()
        .filter(|(name, _)| !NO_SETTING.contains(&name.as_str()))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    super::hex::hex(&Sha256::digest(
        Value::Object(settings).to_string().as_bytes(),
    ))
}

#[cfg(test)]
mod tests;
