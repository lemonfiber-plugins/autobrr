//! The download clients and curators the core hands autobrr, written as autobrr's own
//! download clients, each by the name the core gave it.
//!
//! autobrr answers every password and key redacted, so what it holds cannot be read back
//! to tell whether it changed. The adapter keeps, owner-only in its configuration
//! directory, a digest of each destination it wrote, keyed by the plugin's key, and a
//! destination is unchanged only where autobrr holds it as written and its digest is the
//! one kept.
//!
//! Those kept are the destinations lemonfiber hands autobrr, by the name it gave them. A
//! download client of such a name that the adapter did not add is taken over where it is the
//! only one, is switched on, and its kind, address, port and account are the ones handed: what
//! is handed is written over it and nothing else, and it stays where lemonfiber lets go of it. Any other
//! one of that name is refused rather than written over, and one of another name is never
//! touched.

use std::collections::{BTreeMap, BTreeSet};

use lemonfiber_ports::service::{AnnounceTarget, Credential};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::wire::{Downloader, DownloaderSettings};

/// The file the digests are kept in, in the adapter's configuration directory.
pub const KEPT: &str = "destinations.json";

/// The protocol the core names a curator by.
const SERVARR: &str = "servarr";

/// The kind of autobrr's download client each torrent or Usenet client the core names is
/// written as.
const CLIENTS: [(&str, &str); 4] = [
    ("qbittorrent", "QBITTORRENT"),
    ("transmission", "TRANSMISSION"),
    ("sabnzbd", "SABNZBD"),
    ("nzbget", "NZBGET"),
];

/// The kind each curator is written as, by the media it files.
const CURATORS: [(&str, &str); 4] = [
    ("movies", "RADARR"),
    ("tv", "SONARR"),
    ("music", "LIDARR"),
    ("books", "READARR"),
];

/// Whether autobrr's download client of `kind` is a curator, which follows what it is sent.
#[must_use]
pub fn curates(kind: &str) -> bool {
    CURATORS.iter().any(|(_, curator)| *curator == kind)
}

/// The kinds autobrr reads its host apart from its port.
const HOST_APART: [&str; 2] = ["QBITTORRENT", "TRANSMISSION"];

/// `given` as autobrr's download client.
///
/// # Errors
///
/// What autobrr cannot be handed: a protocol or a curator's media it delivers to none of,
/// or a credential of the wrong kind for it.
pub fn downloader(given: &AnnounceTarget) -> Result<Downloader, String> {
    let kind = if given.protocol.0 == SERVARR {
        let media = given.media_type.as_deref().unwrap_or_default();
        CURATORS
            .iter()
            .find(|(files, _)| *files == media)
            .map(|(_, kind)| *kind)
            .ok_or_else(|| {
                format!(
                    "{} files {}, and autobrr delivers to no curator of it",
                    given.name,
                    if media.is_empty() { "no media" } else { media }
                )
            })?
    } else {
        CLIENTS
            .iter()
            .find(|(protocol, _)| *protocol == given.protocol.0)
            .map(|(_, kind)| *kind)
            .ok_or_else(|| {
                format!(
                    "{} speaks {}, and autobrr delivers to no client of it",
                    given.name, given.protocol.0
                )
            })?
    };
    let apart = HOST_APART.contains(&kind);
    let (username, password, apikey) = match (&given.credential, apart) {
        (Credential::UserPass { username, password }, true) => {
            (username.clone(), password.clone(), String::new())
        }
        (Credential::ApiKey(key), false) => (String::new(), String::new(), key.clone()),
        (Credential::UserPass { .. }, false) => {
            return Err(format!(
                "{} is handed an account, and autobrr reaches it with a key",
                given.name
            ))
        }
        (Credential::ApiKey(_), true) => {
            return Err(format!(
                "{} is handed a key, and autobrr signs in to it with an account",
                given.name
            ))
        }
    };
    Ok(Downloader {
        id: None,
        name: given.name.clone(),
        kind: kind.to_owned(),
        enabled: true,
        host: if apart {
            format!("http://{}", given.host)
        } else {
            format!("http://{}:{}", given.host, given.port)
        },
        port: if apart { given.port } else { 0 },
        tls: false,
        username,
        password,
        settings: DownloaderSettings { apikey },
    })
}

/// The digest of `written`, keyed by `key`, which says whether it changed without holding
/// its credential.
#[must_use]
pub fn digest(key: &str, written: &Downloader) -> String {
    digest_of(key, &[&serde_json::to_string(written).unwrap_or_default()])
}

/// The digest of `parts`, keyed by `key`, each part apart from the next.
#[must_use]
pub fn digest_of(key: &str, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    for part in parts {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    super::hex::hex(&hasher.finalize())
}

/// Whether autobrr's `held` is `written` as far as autobrr answers it.
#[must_use]
pub fn holds_as_written(held: &Downloader, written: &Downloader) -> bool {
    held.kind == written.kind
        && held.host == written.host
        && held.port == written.port
        && held.username == written.username
        && held.enabled == written.enabled
}

/// Whether autobrr's `held`, which the adapter did not add, is the client `written` names: of
/// its kind, at its address and port, under its account.
#[must_use]
pub fn is_the_one(held: &Downloader, written: &Downloader) -> bool {
    held.kind == written.kind
        && (&held.host, held.tls) == (&written.host, written.tls)
        && held.port == written.port
        && held.username == written.username
}

/// What the adapter does to hand autobrr the destinations it is given.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Each destination written over the one of its name, by that one's id.
    pub replaced: Vec<(i64, Downloader)>,
    /// Each destination written over one that was taken over, by that one's id, leaving
    /// everything else of it.
    pub taken: Vec<(i64, Downloader)>,
    /// Each destination autobrr holds none of its name for.
    pub added: Vec<Downloader>,
    /// Each destination autobrr holds that the core no longer gives, by id.
    pub removed: Vec<i64>,
    /// Each destination the core no longer gives that is left where it is, by name: one taken
    /// over, or one another client shares its name with.
    pub left: BTreeSet<String>,
}

impl Plan {
    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What handing `written` to an autobrr holding `held` takes, where `kept` holds the
/// digest of each destination handed over, by its name, `taken` those of them taken over, and
/// `key` keys the digests.
///
/// # Errors
///
/// Each name lemonfiber is asked to give that a download client it did not add and cannot take
/// over holds.
pub fn plan(
    held: &[Downloader],
    written: &[Downloader],
    (kept, taken): (&BTreeMap<String, String>, &BTreeSet<String>),
    key: &str,
) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let mut refused = Vec::new();
    for one in written {
        let named: Vec<&Downloader> = held.iter().filter(|held| held.name == one.name).collect();
        match (kept.get(&one.name), named.as_slice()) {
            (_, []) => plan.added.push(one.clone()),
            (Some(digested), [held, ..]) => {
                if !holds_as_written(held, one) || *digested != digest(key, one) {
                    let over = if taken.contains(&one.name) {
                        &mut plan.taken
                    } else {
                        &mut plan.replaced
                    };
                    over.extend(held.id.map(|id| (id, one.clone())));
                }
            }
            (None, [held]) if is_the_one(held, one) && !held.enabled => refused.push(format!(
                "autobrr holds the download client {} that lemonfiber hands it, and it is switched off; switch it on, or rename it so that lemonfiber makes its own",
                one.name
            )),
            (None, [held]) if is_the_one(held, one) => {
                plan.taken.extend(held.id.map(|id| (id, one.clone())));
            }
            (None, [_]) => refused.push(format!(
                "autobrr holds a download client named {} that lemonfiber did not add; rename it in autobrr",
                one.name
            )),
            (None, more) => refused.push(format!(
                "autobrr holds {} download clients named {} that lemonfiber did not add; rename them in autobrr",
                more.len(),
                one.name
            )),
        }
    }
    if !refused.is_empty() {
        return Err(refused.join("; "));
    }
    let let_go =
        |name: &str| kept.contains_key(name) && !written.iter().any(|one| one.name == name);
    for one in held.iter().filter(|one| let_go(&one.name)) {
        let shared = held.iter().filter(|other| other.name == one.name).count() > 1;
        if shared || taken.contains(&one.name) {
            plan.left.insert(one.name.clone());
        } else {
            plan.removed.extend(one.id);
        }
    }
    Ok(plan)
}

/// `written` over `held`, one autobrr held before, as autobrr answered it: everything else of it
/// as it was, each secret autobrr answers redacted among it, which autobrr then keeps.
#[must_use]
pub fn written_over(held: &Value, written: &Downloader) -> Value {
    let mut over = held.clone();
    let handed = serde_json::to_value(written).unwrap_or_default();
    let settings = handed.get("settings").cloned().unwrap_or_default();
    lay(&mut over, &handed);
    if let Some(within) = over.get_mut("settings") {
        lay(within, &settings);
    }
    over
}

/// Each value `handed` holds laid into `over`, but the settings, which hold more.
fn lay(over: &mut Value, handed: &Value) {
    if let (Some(over), Some(handed)) = (over.as_object_mut(), handed.as_object()) {
        let handed = handed.iter().filter(|(name, _)| *name != "settings");
        over.extend(handed.map(|(name, value)| (name.clone(), value.clone())));
    }
}

/// `written` as autobrr stores it, with `id` where it replaces one.
#[must_use]
pub fn body(written: &Downloader, id: Option<i64>) -> Value {
    let mut stored = written.clone();
    stored.id = id;
    let mut body = serde_json::to_value(stored).unwrap_or_default();
    if let Some(settings) = body.get_mut("settings").and_then(Value::as_object_mut) {
        settings.insert("rules".to_owned(), serde_json::json!({ "enabled": false }));
    }
    body
}

#[cfg(test)]
mod tests;
