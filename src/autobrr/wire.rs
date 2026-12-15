//! What autobrr's API answers and takes, as far as the adapter reads or writes it: every
//! field named here is one autobrr v1.92.0 answers, and every other is passed over.

use serde::{Deserialize, Serialize};

/// One IRC network, with the health of each channel on it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "autobrr answers a network with these flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Network {
    /// Its id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// The server it connects to.
    pub server: String,
    /// The port it connects on.
    pub port: u16,
    /// Whether it connects over TLS.
    pub tls: bool,
    /// The nick it connects as.
    pub nick: String,
    /// Whether it answers as a bot.
    #[serde(default)]
    pub bot_mode: bool,
    /// Whether it is connected now.
    #[serde(default)]
    pub connected: bool,
    /// Each channel on it.
    #[serde(default)]
    pub channels: Vec<Channel>,
}

/// One channel on a network.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Channel {
    /// Its name, `#` and all.
    pub name: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// Whether autobrr is reading it now.
    #[serde(default)]
    pub monitoring: bool,
    /// When it last delivered an announce, as autobrr writes an instant; the zero instant
    /// where it never did.
    #[serde(default)]
    pub last_announce: Option<String>,
}

/// One indexer the operator set up.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Indexer {
    /// Its id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// The identifier of the definition it is set up from.
    pub identifier: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// How it is read: `irc`, `torznab`, `newznab` or `rss`.
    #[serde(default)]
    pub implementation: String,
    /// The address it is reached at.
    #[serde(default)]
    pub base_url: String,
    /// Each setting its definition declares.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// How its definition says it announces, where it announces on IRC.
    #[serde(default)]
    pub irc: Option<Irc>,
}

/// One setting an indexer definition declares.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Setting {
    /// Its name.
    pub name: String,
    /// Its kind: `text` or `secret`.
    #[serde(default, rename = "type")]
    pub kind: String,
}

/// How a definition announces on IRC.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Irc {
    /// The network's name.
    pub network: String,
    /// The server it is on.
    pub server: String,
    /// Each channel it announces in.
    #[serde(default)]
    pub channels: Vec<Announcing>,
}

/// One channel a definition announces in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Announcing {
    /// Its name.
    pub name: String,
    /// The nicks that announce in it.
    #[serde(default)]
    pub announcers: Vec<String>,
    /// How an announce in it is read.
    pub parse: Parse,
}

/// How an announce is read: each of its lines, in turn.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Parse {
    /// Each line.
    #[serde(default)]
    pub lines: Vec<Line>,
}

/// One line of an announce.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Line {
    /// The pattern it is read by, in Go's regular expressions.
    pub pattern: String,
    /// Each line the definition proves the pattern with.
    #[serde(default)]
    pub tests: Vec<Proven>,
}

/// A line a definition proves its pattern with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Proven {
    /// The line.
    pub line: String,
}

/// One line a channel delivered, as its history holds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Message {
    /// The nick that said it.
    pub nick: String,
    /// The line.
    pub msg: String,
    /// When, as autobrr writes an instant.
    pub time: String,
}

/// One download client or curator autobrr delivers to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Downloader {
    /// Its id, none for one not stored yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    /// Its name.
    pub name: String,
    /// Its kind: `QBITTORRENT`, `RADARR` and the like.
    #[serde(rename = "type")]
    pub kind: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// Where it is reached.
    pub host: String,
    /// The port it is reached on, where its kind reads one apart from `host`.
    pub port: u16,
    /// Whether it is reached over TLS.
    #[serde(default)]
    pub tls: bool,
    /// The account it is signed in to with, where it takes one.
    #[serde(default)]
    pub username: String,
    /// That account's password, which autobrr answers redacted.
    #[serde(default)]
    pub password: String,
    /// Its key and its rules.
    #[serde(default)]
    pub settings: DownloaderSettings,
}

/// A download client's key and rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloaderSettings {
    /// Its API key, where it takes one, which autobrr answers redacted.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub apikey: String,
}

/// A page of the release log.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Releases {
    /// Each release on it, newest first.
    #[serde(default)]
    pub data: Vec<Release>,
    /// The cursor the next page is asked from, none at the last.
    #[serde(default)]
    pub next_cursor: i64,
}

/// One release autobrr recorded: one a filter matched.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    /// Its id.
    pub id: i64,
    /// The release's name.
    pub name: String,
    /// The filter that matched it.
    pub filter: String,
    /// The filter's verdict: `FILTER_APPROVED` where it matched.
    pub filter_status: String,
    /// The indexer it was announced on.
    pub indexer: ReleaseIndexer,
    /// When it was recorded, as autobrr writes an instant.
    pub timestamp: String,
    /// What each action did with it.
    #[serde(default)]
    pub action_status: Vec<ActionStatus>,
}

/// The indexer a release was announced on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseIndexer {
    /// Its name.
    pub name: String,
    /// The identifier of its definition.
    pub identifier: String,
}

/// What one action did with a release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ActionStatus {
    /// `PUSH_APPROVED`, `PUSH_REJECTED`, `PUSH_ERROR` or `PENDING`.
    pub status: String,
    /// The action's name.
    pub action: String,
    /// The action, by id.
    #[serde(default)]
    pub action_id: i64,
    /// The download client it delivers to, by name, where autobrr recorded one.
    #[serde(default)]
    pub client: String,
    /// What was said of it.
    #[serde(default)]
    pub rejections: Vec<String>,
    /// The filter whose action it is.
    #[serde(default)]
    pub filter: String,
    /// The filter whose action it is, by id.
    #[serde(default)]
    pub filter_id: i64,
    /// When the action ran, as autobrr writes an instant.
    #[serde(default)]
    pub timestamp: String,
}

/// One filter, as the list of filters answers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Listed {
    /// Its id.
    pub id: i64,
    /// Its name.
    pub name: String,
}

/// One filter, whole, as autobrr answers it by its id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Filter {
    /// Its id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// The order it is held against a line in, the highest first.
    #[serde(default)]
    pub priority: i64,
    /// The most grabs inside its window, none where it holds no cap.
    #[serde(default)]
    pub max_downloads: u32,
    /// The window's unit: `MINUTE` to `MONTH`, or `EVER`.
    #[serde(default)]
    pub max_downloads_unit: String,
    /// How many units a rolling window spans.
    #[serde(default)]
    pub max_downloads_period: u32,
    /// `FIXED` or `ROLLING`.
    #[serde(default)]
    pub max_downloads_window_type: String,
    /// Each action it runs on a match.
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Each indexer it is held against.
    #[serde(default)]
    pub indexers: Vec<FilterIndexer>,
}

/// One action a filter runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Action {
    /// Its id.
    #[serde(default)]
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its kind: `QBITTORRENT`, `WEBHOOK` and the like.
    #[serde(rename = "type")]
    pub kind: String,
    /// Whether it is enabled.
    pub enabled: bool,
    /// The download client it delivers to, by id, where it delivers to one.
    #[serde(default)]
    pub client_id: i64,
}

/// An indexer a filter is held against.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FilterIndexer {
    /// The identifier of its definition.
    pub identifier: String,
}

/// An API key autobrr made, answered once.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Made {
    /// The key.
    pub key: String,
}

/// autobrr's own settings, as far as the adapter reads them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Config {
    /// The level it logs at.
    pub log_level: String,
    /// The file it logs to, empty where it logs to its output alone.
    #[serde(default)]
    pub log_path: String,
}
