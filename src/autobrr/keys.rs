//! The operator's tracker keys, entered once as the secret `tracker-keys` and written into
//! autobrr: one line for each, `<indexer>.<setting>=<value>`, where `<indexer>` is the
//! identifier of an indexer the operator set up in autobrr and `<setting>` one of its
//! settings, or `irc.<setting>` one of its IRC network's.
//!
//! No value is ever said back: a line that is not one is refused by its number, and a
//! key autobrr has no place for by its indexer and setting.

use serde_json::Value;

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;

use super::api::Api;
use super::known::Tracker;
use super::wire::{Indexer, Network};

/// The part of `upstream.json` holding the operator's tracker keys.
pub const TRACKER_KEYS: &str = "tracker_keys";

/// What a setting of an IRC network is named after in a key.
const IRC: &str = "irc.";

/// The settings of an IRC network a key may set, by the name a definition gives each.
const NETWORK_SETTINGS: [&str; 5] = [
    "nick",
    "pass",
    "invite_command",
    "auth.account",
    "auth.password",
];

/// The mechanism autobrr reads a `NickServ` password with.
const NICKSERV: &str = "NICKSERV";

/// One key.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    /// The identifier of the indexer it is for.
    pub indexer: String,
    /// Where it goes.
    pub setting: Setting,
    /// The key.
    pub value: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Key")
            .field("indexer", &self.indexer)
            .field("setting", &self.setting)
            .finish_non_exhaustive()
    }
}

/// Where a key goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    /// A setting of the indexer.
    Indexer(String),
    /// A setting of the indexer's IRC network.
    Network(String),
}

impl Setting {
    /// The setting, as a key names it.
    #[must_use]
    pub fn named(&self) -> String {
        match self {
            Self::Indexer(name) => name.clone(),
            Self::Network(name) => format!("{IRC}{name}"),
        }
    }
}

/// Each key `written` holds, a blank line passed over.
///
/// # Errors
///
/// Which line is not `<indexer>.<setting>=<value>`, by its number, saying nothing of what
/// it holds.
pub fn read(written: &str) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    for (number, line) in written.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let not_one = || {
            format!(
                "line {} of the tracker keys is not <indexer>.<setting>=<value>",
                number + 1
            )
        };
        let (named, value) = line.split_once('=').ok_or_else(not_one)?;
        let (indexer, setting) = named.trim().split_once('.').ok_or_else(not_one)?;
        let spelled = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        };
        let value = value.trim();
        if !spelled(indexer) || !spelled(setting) || value.is_empty() {
            return Err(not_one());
        }
        let setting = match setting.strip_prefix(IRC) {
            Some(network) if NETWORK_SETTINGS.contains(&network) => {
                Setting::Network(network.to_owned())
            }
            Some(_) => {
                return Err(format!(
                "line {} of the tracker keys names an IRC setting autobrr does not take: one of {}",
                number + 1,
                NETWORK_SETTINGS.join(", ")
            ))
            }
            None => Setting::Indexer(setting.to_owned()),
        };
        keys.push(Key {
            indexer: indexer.to_ascii_lowercase(),
            setting,
            value: value.to_owned(),
        });
    }
    Ok(keys)
}

/// Write each of `keys` into `live`, where `indexers`, `networks` and `trackers` are what
/// it holds.
///
/// # Errors
///
/// [`Failure`] where a key names an indexer autobrr holds none for, a setting its
/// definition does not declare, or autobrr refuses; before anything is written where it
/// is the first two.
pub async fn write(
    live: &Api,
    keys: &[Key],
    (indexers, networks, trackers): (&[Indexer], &[Network], &[Tracker]),
) -> Result<(), Failure> {
    let mut placed = Vec::with_capacity(keys.len());
    for key in keys {
        let indexer = indexers
            .iter()
            .find(|indexer| indexer.identifier.eq_ignore_ascii_case(&key.indexer))
            .ok_or_else(|| {
                live.refused(&format!(
                    "the tracker keys name {}, and autobrr holds no indexer for it; add it in autobrr first",
                    key.indexer
                ))
            })?;
        let place = match &key.setting {
            Setting::Indexer(name) => {
                if !indexer.settings.iter().any(|setting| &setting.name == name) {
                    return Err(live.refused(&format!(
                        "the tracker keys name {}.{name}, and its definition declares no setting {name}",
                        key.indexer
                    )));
                }
                format!("/api/indexer/{}", indexer.id)
            }
            Setting::Network(_) => {
                let network = trackers
                    .iter()
                    .find(|tracker| tracker.identifier == indexer.identifier)
                    .and_then(|tracker| {
                        networks
                            .iter()
                            .find(|network| network.server.eq_ignore_ascii_case(&tracker.server))
                    })
                    .ok_or_else(|| {
                        live.refused(&format!(
                            "the tracker keys name {}.{}, and autobrr holds no IRC network for {}",
                            key.indexer,
                            key.setting.named(),
                            key.indexer
                        ))
                    })?;
                format!("/api/irc/network/{}", network.id)
            }
        };
        placed.push((key, place));
    }
    for (key, place) in placed {
        let mut held: Value = live.get(&place).await?;
        set(&mut held, &key.setting, &key.value);
        live.tell(Method::Put, &place, Some(&held)).await?;
    }
    Ok(())
}

/// `held`, an indexer or network as autobrr answers it, with `setting` set to `value`.
fn set(held: &mut Value, setting: &Setting, value: &str) {
    let text = Value::String(value.to_owned());
    match setting {
        Setting::Indexer(name) => {
            if let Some(settings) = held.get_mut("settings").and_then(Value::as_object_mut) {
                settings.insert(name.clone(), text);
            }
        }
        Setting::Network(name) => match name.split_once('.') {
            Some((_, part)) => {
                if let Some(auth) = held.get_mut("auth").and_then(Value::as_object_mut) {
                    auth.insert(part.to_owned(), text);
                    let unset = auth
                        .get("mechanism")
                        .and_then(Value::as_str)
                        .is_none_or(|mechanism| mechanism.is_empty() || mechanism == "NONE");
                    if part == "password" && unset {
                        auth.insert("mechanism".to_owned(), Value::String(NICKSERV.to_owned()));
                    }
                }
            }
            None => {
                if let Some(network) = held.as_object_mut() {
                    network.insert(name.clone(), text);
                }
            }
        },
    }
}

#[cfg(test)]
mod tests;
