//! The download clients and curators the core hands autobrr, written as autobrr's own
//! download clients, each by the name the core gave it.
//!
//! autobrr answers every password and key redacted, so what it holds cannot be read back
//! to tell whether it changed. The adapter keeps, owner-only in its configuration
//! directory, a digest of each destination it wrote, keyed by the plugin's key, and a
//! destination is unchanged only where autobrr holds it as written and its digest is the
//! one kept.
//!
//! Those kept are the destinations lemonfiber added, by the name it gave them, and the
//! only ones it replaces or removes: a download client the operator added in autobrr is
//! never touched, and one holding a name lemonfiber is asked to give is refused rather
//! than written over.

use std::collections::BTreeMap;
use std::fmt::Write as _;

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
    hex(&hasher.finalize())
}

/// `bytes`, two lowercase hexadecimal digits each.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(
        String::with_capacity(bytes.len() * 2),
        |mut written, byte| {
            let _ = write!(written, "{byte:02x}");
            written
        },
    )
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

/// What the adapter does to hand autobrr the destinations it is given.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Each destination written over the one of its name, by that one's id.
    pub replaced: Vec<(i64, Downloader)>,
    /// Each destination autobrr holds none of its name for.
    pub added: Vec<Downloader>,
    /// Each destination autobrr holds that the core no longer gives, by id.
    pub removed: Vec<i64>,
}

impl Plan {
    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.replaced.is_empty() && self.added.is_empty() && self.removed.is_empty()
    }
}

/// What handing `written` to an autobrr holding `held` takes, where `kept` holds the
/// digest of each destination lemonfiber added, by its name, and `key` keys them.
///
/// # Errors
///
/// Which download client the operator added holds a name lemonfiber is asked to give.
pub fn plan(
    held: &[Downloader],
    written: &[Downloader],
    kept: &BTreeMap<String, String>,
    key: &str,
) -> Result<Plan, String> {
    let mut plan = Plan::default();
    for one in written {
        match held.iter().find(|held| held.name == one.name) {
            Some(_) if !kept.contains_key(&one.name) => {
                return Err(format!(
                    "autobrr holds a download client named {} that lemonfiber did not add; rename it in autobrr",
                    one.name
                ));
            }
            Some(held) => {
                let same =
                    holds_as_written(held, one) && kept.get(&one.name) == Some(&digest(key, one));
                if !same {
                    if let Some(id) = held.id {
                        plan.replaced.push((id, one.clone()));
                    }
                }
            }
            None => plan.added.push(one.clone()),
        }
    }
    plan.removed = held
        .iter()
        .filter(|held| kept.contains_key(&held.name))
        .filter(|held| !written.iter().any(|one| one.name == held.name))
        .filter_map(|held| held.id)
        .collect();
    Ok(plan)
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
