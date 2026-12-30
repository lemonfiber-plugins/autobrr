//! An autobrr and its decider, simulated over the API the adapter asks, holding what the
//! pinned image was recorded holding, with fakes for every key and account.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lemonfiber_fixtures::http::Fake;
use lemonfiber_ports::http::{Http, Method, Request, Response};
use serde_json::{json, Value};

use super::decided::{Decided, PATH};
use super::{Autobrr, Places};

/// The plugin's key, as the core writes it.
pub const KEY: &str = "fake-plugin-key";

/// The account lemonfiber minted, as the core writes it.
pub const USERNAME: &str = "fake-user";
pub const PASSWORD: &str = "fake-password";

/// The byte the decider's account is made from, every one of its password's.
pub const DECIDER_BYTE: u8 = 0x5a;

/// Randomness that is every time the one byte it holds, or none where it holds none.
pub struct Fixed(pub u8);

impl lemonfiber_ports::random::Random for Fixed {
    fn bytes(&self, n: usize) -> Option<Vec<u8>> {
        Some(vec![self.0; n])
    }
}

/// Randomness the system could not give.
pub struct Exhausted;

impl lemonfiber_ports::random::Random for Exhausted {
    fn bytes(&self, _n: usize) -> Option<Vec<u8>> {
        None
    }
}

/// The token the decider calls back with.
pub const TOKEN: &str = "fake-decided-token";

/// The token a filter lemonfiber made asks the adapter with.
pub const LIMIT_TOKEN: &str = "fake-limit-token";

/// The operator's RSS key on `IPTorrents`, which no tracker key names.
pub const RSSKEY: &str = "fake-operator-rsskey";

/// The password the operator's IRC network signs in with.
pub const NETWORK_PASS: &str = "fake-network-pass";

/// The key a tracker's indexer holds, a fake that must never be said back.
pub const PASSKEY: &str = "fake-passkey-never-said";

/// Where the live instance answers.
pub const LIVE_AT: &str = "http://autobrr:7474";

/// Where the decider answers.
pub const DECIDER_AT: &str = "http://autobrr-decider:7474";

/// Where the decider reaches the adapter.
pub const REACHED_AT: &str = "http://autobrr-adapter:8080";

/// The line `IPTorrents` announces a film with, as its definition proves.
pub const FILM: &str = "[Movies/XviD] The Movie 2010 DVDRip XviD-GROUP - http://www.iptorrents.com/details.php?id=000000 - 7.63 GB";

/// The release that line announces.
pub const FILM_RELEASE: &str = "The Movie 2010 DVDRip XviD-GROUP";

/// The line it announces an episode with.
pub const EPISODE: &str = "[TV/x264] Some Show S01E01 720p HDTV x264-GROUP - http://www.iptorrents.com/details.php?id=000001 - 1.00 GB";

/// A line no pattern of its definition reads.
pub const GARBLED: &str = "garbled line nobody reads";

/// A directory of its own for one test, gone when it is dropped.
pub struct Directory(PathBuf);

static MADE: AtomicUsize = AtomicUsize::new(0);

impl Directory {
    /// A new, empty one.
    pub fn new() -> Self {
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("autobrr-adapter-{}-{made}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        assert!(std::fs::create_dir_all(&path).is_ok());
        Self(path)
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// A directory within it, made.
    pub fn within(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        assert!(std::fs::create_dir_all(&path).is_ok());
        path
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The upstream's credential as the core writes it into `directory`, with `parts` beside
/// the account and the token.
pub fn credential(directory: &Path, parts: &[(&str, &str)]) {
    let mut written = json!({ "username": USERNAME, "password": PASSWORD,
        "decided_token": TOKEN, "limit_token": LIMIT_TOKEN });
    for (name, value) in parts {
        written[*name] = json!(value);
    }
    assert!(std::fs::write(directory.join("upstream.json"), written.to_string()).is_ok());
}

/// What a filter says of a line, the decider's judge: whether it catches it, or why not.
pub type Judge = Arc<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>;

/// One autobrr's state.
#[derive(Default)]
pub struct State {
    pub onboarded: bool,
    pub account: Option<(String, String)>,
    pub keys: Vec<(i64, String)>,
    pub indexers: Vec<Value>,
    pub networks: Vec<Value>,
    pub filters: Vec<Value>,
    pub downloaders: Vec<Value>,
    pub releases: Vec<Value>,
    pub history: BTreeMap<String, Vec<Value>>,
    pub refused_tests: BTreeMap<String, String>,
    pub refused_filter: Option<String>,
    pub refused_writes: bool,
    pub misheard: bool,
    pub next: i64,
    pub asked: Vec<(Method, String, Option<String>)>,
}

impl State {
    fn id(&mut self) -> i64 {
        self.next += 1;
        self.next
    }
}

/// One autobrr, simulated.
pub struct Simulated {
    pub state: Mutex<State>,
    pub judge: Mutex<Option<Judge>>,
    pub decided: Mutex<Option<Arc<Decided>>>,
    pub log: PathBuf,
    pub quiet: std::sync::atomic::AtomicBool,
}

impl Simulated {
    fn new(log: PathBuf) -> Self {
        Self {
            state: Mutex::new(State::default()),
            judge: Mutex::new(None),
            decided: Mutex::new(None),
            log,
            quiet: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Its state, to read or change.
    pub fn held(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every request it was asked, as method and path.
    pub fn asked(&self) -> Vec<(Method, String, Option<String>)> {
        self.held().asked.clone()
    }

    fn logged(&self, entry: &Value) {
        use std::io::Write as _;
        let opened = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log);
        let _ = opened.and_then(|mut file| writeln!(file, "{entry}"));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each route the simulated autobrr answers"
    )]
    fn answer(&self, request: &Request, path: &str) -> Response {
        let body: Value = request
            .body
            .as_deref()
            .and_then(|body| serde_json::from_str(body).ok())
            .unwrap_or(Value::Null);
        let mut state = self.held();
        state
            .asked
            .push((request.method, path.to_owned(), request.body.clone()));
        let keyed = request.headers.iter().any(|(name, value)| {
            name == "X-API-Token" && state.keys.iter().any(|(_, key)| key == value)
        });
        let session = request
            .headers
            .iter()
            .any(|(name, value)| name == "Cookie" && value == "user_session=fake-session");
        let (route, _) = path.split_once('?').unwrap_or((path, ""));
        let segments: Vec<&str> = route.trim_start_matches("/api/").split('/').collect();
        match (request.method, segments.as_slice()) {
            (Method::Get, ["healthz", "liveness"]) => text(200, "OK"),
            (Method::Get, ["auth", "onboard"]) => {
                if state.onboarded {
                    text(503, "onboarding unavailable: user already registered")
                } else {
                    text(204, "")
                }
            }
            (Method::Post, ["auth", "onboard"]) => {
                state.onboarded = true;
                state.account = Some((
                    body["username"].as_str().unwrap_or_default().to_owned(),
                    body["password"].as_str().unwrap_or_default().to_owned(),
                ));
                text(200, "")
            }
            (Method::Post, ["auth", "login"]) => {
                let signed_in = state.account.as_ref().is_some_and(|(username, password)| {
                    body["username"] == username.as_str() && body["password"] == password.as_str()
                });
                if signed_in {
                    Response {
                        status: 204,
                        headers: vec![(
                            "Set-Cookie".to_owned(),
                            "user_session=fake-session; Path=/; HttpOnly".to_owned(),
                        )],
                        body: String::new(),
                    }
                } else {
                    text(403, "")
                }
            }
            (Method::Get, ["keys"]) if session => {
                let listed: Vec<Value> = state
                    .keys
                    .iter()
                    .map(|(id, _)| json!({ "id": id, "name": "lemonfiber" }))
                    .collect();
                text(200, &Value::Array(listed).to_string())
            }
            (Method::Delete, ["keys", id]) if session => {
                state.keys.retain(|(held, _)| held.to_string() != *id);
                text(204, "")
            }
            (Method::Post, ["keys"]) if session => {
                let id = state.id();
                let key = format!("fake-api-key-{id}");
                state.keys.push((id, key.clone()));
                text(201, &json!({ "id": id, "name": "lemonfiber", "key": key, "scopes": body["scopes"] }).to_string())
            }
            _ if !keyed => text(403, "Forbidden\n"),
            (Method::Get, ["indexer"]) => text(200, &listed(&state.indexers).to_string()),
            (Method::Get, ["indexer", id]) => found(&state.indexers, id),
            (Method::Post, ["indexer"]) => made(&mut state, |state| &mut state.indexers, body),
            (Method::Put, ["indexer", id]) => {
                replaced(&mut state, |state| &mut state.indexers, id, &body)
            }
            (Method::Delete, ["indexer", id]) => {
                removed(&mut state, |state| &mut state.indexers, id)
            }
            (Method::Get, ["irc"]) => text(200, &redacted(&state.networks).to_string()),
            (Method::Get, ["irc", "network", id]) => found(&state.networks, id),
            (Method::Post, ["irc"]) => made(&mut state, |state| &mut state.networks, body),
            (Method::Put, ["irc", "network", id]) => {
                replaced(&mut state, |state| &mut state.networks, id, &body)
            }
            (Method::Delete, ["irc", "network", id]) => {
                removed(&mut state, |state| &mut state.networks, id)
            }
            (Method::Get, ["irc", "network", _, "channel", channel, "history"]) => text(
                200,
                &Value::Array(state.history.get(*channel).cloned().unwrap_or_default()).to_string(),
            ),
            (Method::Post, ["irc", "network", _, "channel", _, "announce", "process"]) => {
                let filters = state.filters.clone();
                drop(state);
                self.decide(body["msg"].as_str().unwrap_or_default(), &filters);
                text(204, "")
            }
            (Method::Get, ["filters"]) => {
                let listed: Vec<Value> = state
                    .filters
                    .iter()
                    .map(|filter| json!({ "id": filter["id"], "name": filter["name"], "enabled": filter["enabled"] }))
                    .collect();
                text(200, &Value::Array(listed).to_string())
            }
            (Method::Get, ["filters", id]) => found(&state.filters, id),
            (Method::Post | Method::Put, ["filters", ..])
                if segments.len() < 3
                    && !super::mirror::LISTS
                        .iter()
                        .all(|list| body[*list].is_array()) =>
            {
                text(
                    500,
                    r#"{"message":"NOT NULL constraint failed: filter.resolutions"}"#,
                )
            }
            (Method::Post, ["filters"])
                if state.refused_filter.is_some()
                    && state.refused_filter.as_deref() == body["name"].as_str() =>
            {
                text(500, "")
            }
            (Method::Post, ["filters"]) => {
                let mut kept = body;
                kept["indexers"] = json!([]);
                kept["actions"] = json!([]);
                made(&mut state, |state| &mut state.filters, kept)
            }
            (Method::Put, ["filters", _]) if state.refused_writes => text(500, ""),
            (Method::Put, ["filters", id]) => {
                let body = stored(&mut state, id, body);
                replaced(&mut state, |state| &mut state.filters, id, &body)
            }
            (Method::Put, ["filters", id, "enabled"]) => {
                for one in state.filters.iter_mut().filter(|one| is(one, id)) {
                    one["enabled"] = body["enabled"].clone();
                    one["updated_at"] = json!("2026-12-30T00:00:00Z");
                }
                text(204, "")
            }
            (Method::Delete, ["actions", id]) => {
                for one in &mut state.filters {
                    if let Some(actions) = one["actions"].as_array_mut() {
                        actions.retain(|action| !is(action, id));
                    }
                }
                text(204, "")
            }
            (Method::Delete, ["filters", id]) => {
                removed(&mut state, |state| &mut state.filters, id)
            }
            (Method::Get, ["downloaders"]) => text(200, &redacted(&state.downloaders).to_string()),
            (Method::Post, ["downloaders", "test"]) => {
                let name = body["name"].as_str().unwrap_or_default();
                match state.refused_tests.get(name) {
                    Some(why) => text(500, &json!({ "message": why }).to_string()),
                    None => text(204, ""),
                }
            }
            (Method::Post, ["downloaders"]) => {
                made(&mut state, |state| &mut state.downloaders, body)
            }
            (Method::Put, ["downloaders"]) => {
                let id = body["id"].to_string();
                replaced(&mut state, |state| &mut state.downloaders, &id, &body)
            }
            (Method::Delete, ["downloaders", id]) => {
                removed(&mut state, |state| &mut state.downloaders, id)
            }
            (Method::Get, ["release"]) => {
                let cursor: i64 = path
                    .split_once("cursor=")
                    .and_then(|(_, cursor)| cursor.split('&').next())
                    .and_then(|cursor| cursor.parse().ok())
                    .unwrap_or_default();
                let limit: usize = path
                    .split_once("limit=")
                    .and_then(|(_, limit)| limit.split('&').next())
                    .and_then(|limit| limit.parse().ok())
                    .unwrap_or(20);
                let page: Vec<Value> = state
                    .releases
                    .iter()
                    .filter(|release| {
                        cursor == 0 || release["id"].as_i64().unwrap_or_default() < cursor
                    })
                    .take(limit)
                    .cloned()
                    .collect();
                let next = page
                    .last()
                    .map_or(0, |release| release["id"].as_i64().unwrap_or_default());
                text(
                    200,
                    &json!({ "data": page, "next_cursor": next }).to_string(),
                )
            }
            _ => text(404, "404 page not found\n"),
        }
    }

    fn decide(&self, line: &str, filters: &[Value]) {
        if self.quiet.load(Ordering::Relaxed) {
            return;
        }
        if line.contains(GARBLED) {
            self.logged(&json!({ "level": "debug", "line": line, "message": "line did not match expected regex pattern" }));
            return;
        }
        let judge = self
            .judge
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut held: Vec<&Value> = filters
            .iter()
            .filter(|filter| {
                filter["enabled"] == true
                    && filter["indexers"]
                        .as_array()
                        .is_some_and(|indexers| !indexers.is_empty())
            })
            .collect();
        if held.is_empty() {
            self.logged(
                &json!({ "level": "debug", "message": "no active filters found for indexer" }),
            );
            return;
        }
        held.sort_by_key(|filter| {
            std::cmp::Reverse(filter["priority"].as_i64().unwrap_or_default())
        });
        for filter in held {
            let name = filter["name"].as_str().unwrap_or_default();
            let said = judge.as_ref().map_or(Ok(()), |judge| judge(line, name));
            match said {
                Ok(()) => {
                    self.logged(
                        &json!({ "level": "info", "filter": name, "message": "filter matched!" }),
                    );
                    for action in filter["actions"].as_array().into_iter().flatten() {
                        self.called(action["webhook_host"].as_str().unwrap_or_default());
                    }
                    return;
                }
                Err(why) => {
                    self.logged(&json!({ "level": "debug", "filter": name, "rejections": why, "message": "filter rejected release" }));
                }
            }
        }
    }

    fn called(&self, hook: &str) {
        let called = hook.strip_prefix(&format!("{REACHED_AT}{PATH}/"));
        let (token, place) = called
            .and_then(|rest| rest.split_once('/'))
            .unwrap_or_default();
        let decided = self
            .decided
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let (Some(decided), Ok(place)) = (decided, place.parse()) {
            decided.heard(token, place);
        }
    }
}

/// Whether `one` is held by `id`.
fn is(one: &Value, id: &str) -> bool {
    one["id"].as_i64().is_some() && id.parse::<i64>().ok() == one["id"].as_i64()
}

fn text(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.to_owned(),
    }
}

fn redacted(held: &[Value]) -> Value {
    Value::Array(
        held.iter()
            .map(|one| {
                let mut one = one.clone();
                for field in ["password", "pass"] {
                    if one
                        .get(field)
                        .and_then(Value::as_str)
                        .is_some_and(|value| !value.is_empty())
                    {
                        one[field] = json!("<redacted>");
                    }
                }
                if let Some(settings) = one.get_mut("settings").and_then(Value::as_object_mut) {
                    for value in settings.values_mut() {
                        if value.is_string() {
                            *value = json!("<redacted>");
                        }
                    }
                }
                one
            })
            .collect(),
    )
}

/// Indexers as autobrr lists them: each setting its definition declares, by name.
fn listed(indexers: &[Value]) -> Value {
    Value::Array(
        indexers
            .iter()
            .map(|indexer| {
                let mut listed = indexer.clone();
                let settings: Vec<Value> = indexer["settings"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, _)| json!({ "name": name, "type": "secret", "value": "<redacted>" }))
                    .collect();
                listed["settings"] = Value::Array(settings);
                listed
            })
            .collect(),
    )
}

fn found(held: &[Value], id: &str) -> Response {
    let one: Vec<Value> = held.iter().filter(|one| is(one, id)).cloned().collect();
    if one.is_empty() {
        return text(404, r#"{"message":"not found"}"#);
    }
    text(200, &redacted(&one)[0].to_string())
}

/// `body` as autobrr stores it over the filter `id`: an action without an id is a new one, one
/// it is not given stays, and a setting that says nothing is not answered.
fn stored(state: &mut State, id: &str, mut body: Value) -> Value {
    let before: Vec<Value> = state
        .filters
        .iter()
        .filter(|one| is(one, id))
        .flat_map(|one| one["actions"].as_array().cloned().unwrap_or_default())
        .collect();
    let mut actions = body["actions"].as_array().cloned().unwrap_or_default();
    for action in &mut actions {
        if action["id"].as_i64().is_none() {
            action["id"] = json!(state.id());
        }
    }
    let given: Vec<Option<i64>> = actions.iter().map(|action| action["id"].as_i64()).collect();
    actions.extend(
        before
            .into_iter()
            .filter(|one| !given.contains(&one["id"].as_i64())),
    );
    body["actions"] = Value::Array(actions);
    if state.misheard {
        body["external"] = json!([]);
    }
    if let Some(fields) = body.as_object_mut() {
        fields.retain(|_, value| *value != json!([]) && *value != json!(""));
    }
    body
}

type Field = fn(&mut State) -> &mut Vec<Value>;

fn made(state: &mut State, field: Field, mut body: Value) -> Response {
    let id = state.id();
    body["id"] = json!(id);
    field(state).push(body.clone());
    text(201, &body.to_string())
}

fn replaced(state: &mut State, field: Field, id: &str, body: &Value) -> Response {
    for one in field(state).iter_mut().filter(|one| is(one, id)) {
        let mut kept = body.clone();
        unredacted(&mut kept, one);
        kept["id"] = one["id"].clone();
        *one = kept;
    }
    text(200, "")
}

fn unredacted(written: &mut Value, held: &Value) {
    for field in ["password", "pass"] {
        if written.get(field) == Some(&json!("<redacted>")) {
            written[field] = held[field].clone();
        }
    }
    if let (Some(settings), Some(kept)) = (
        written.get_mut("settings").and_then(Value::as_object_mut),
        held.get("settings").and_then(Value::as_object),
    ) {
        for (name, value) in settings.iter_mut() {
            if value == "<redacted>" {
                *value = kept.get(name).cloned().unwrap_or_default();
            }
        }
    }
}

fn removed(state: &mut State, field: Field, id: &str) -> Response {
    field(state).retain(|one| !is(one, id));
    text(204, "")
}

/// How `IPTorrents` announces, as the pinned image answers it beside the indexer.
pub fn irc() -> Value {
    json!({
        "network": "IPTorrents",
        "server": "irc.iptorrents.com",
        "channels": [{
            "name": "#ipt.announce",
            "announcers": ["IPT", "IPT_Announce", "FunTimes"],
            "parse": {
                "type": "single",
                "lines": [{
                    "pattern": r"\[(?P<category>.+?)] (?P<releaseName>.*?)\s*(?:(?P<freeleech>FREELEECH))? - (?P<baseUrl>https?\:\/\/.+\/).+id=(?P<torrentId>\d+) - (?P<torrentSize>.*)",
                    "tests": [
                        { "line": "[Movies/XviD] The Movie 2010 DVDRip XviD-GROUP FREELEECH - http://www.iptorrents.com/details.php?id=000000 - 7.63 GB" },
                        { "line": FILM }
                    ]
                }]
            }
        }]
    })
}

/// The live instance as the operator set it up: `IPTorrents`, its network, a `qBittorrent`,
/// and the filters `films` and `shows` held against it.
pub fn operators(live: &Simulated) {
    let mut state = live.held();
    state.onboarded = true;
    state.account = Some((USERNAME.to_owned(), PASSWORD.to_owned()));
    state.indexers.push(json!({
        "id": 1, "name": "IPTorrents", "identifier": "ipt", "enabled": true, "implementation": "irc",
        "base_url": "https://iptorrents.com/", "settings": { "passkey": PASSKEY, "rsskey": RSSKEY }, "irc": irc()
    }));
    state.networks.push(json!({
        "id": 1, "name": "IPTorrents", "enabled": true, "server": "irc.iptorrents.com", "port": 6697,
        "tls": true, "nick": "operator_bot", "pass": NETWORK_PASS, "auth": { "mechanism": "NONE" },
        "invite_command": "", "bot_mode": false, "connected": true,
        "channels": [{ "id": 1, "enabled": true, "name": "#ipt.announce", "monitoring": true,
                       "last_announce": "2026-12-13T20:31:12Z" },
                     { "id": 2, "enabled": true, "name": "#ipt.chat", "monitoring": true }]
    }));
    state.downloaders.push(json!({
        "id": 1, "name": "qbit", "type": "QBITTORRENT", "enabled": true, "host": "http://qbittorrent",
        "port": 8080, "tls": false, "username": "fake", "password": "fake-qbit-password", "settings": { "apikey": "" }
    }));
    let filter = |id: i64, name: &str, priority: i64, cap: u32| {
        json!({
            "id": id, "name": name, "enabled": true, "priority": priority, "max_downloads": cap,
            "max_downloads_unit": if cap > 0 { "HOUR" } else { "" }, "match_releases": "",
            "indexers": [{ "id": 1, "identifier": "ipt", "name": "IPTorrents" }],
            "actions": [{ "id": id, "name": format!("to {name}"), "type": "QBITTORRENT", "enabled": true, "client_id": 1 }],
            "external": [{ "name": "a script" }], "delay": 30, "smart_episode": true,
        })
    };
    state.filters.push(filter(1, "films", 10, 1));
    state.filters.push(filter(2, "shows", 5, 0));
    state.next = 100;
}

/// A live instance and a decider, simulated, and the transport that reaches both.
pub struct Pair {
    pub live: Arc<Simulated>,
    pub decider: Arc<Simulated>,
    pub http: Arc<dyn Http>,
}

impl Pair {
    /// A pair, the decider logging into `decider_directory`.
    pub fn new(decider_directory: &Path) -> Self {
        let logs = decider_directory.join(super::log::DIRECTORY);
        assert!(std::fs::create_dir_all(&logs).is_ok());
        let live = Arc::new(Simulated::new(decider_directory.join("live.log")));
        let decider = Arc::new(Simulated::new(logs.join(super::log::FILE)));
        let (to_live, to_decider) = (Arc::clone(&live), Arc::clone(&decider));
        let http: Arc<dyn Http> = Fake::handing(move |request: Request| {
            let answered = match request.url.strip_prefix(LIVE_AT) {
                Some(path) => to_live.answer(&request, path),
                None => to_decider.answer(&request, request.url.trim_start_matches(DECIDER_AT)),
            };
            Box::pin(async move { Ok(answered) })
        });
        Self {
            live,
            decider,
            http,
        }
    }
}

/// An autobrr adapter on `pair`, its own directory at `configuration`, the live
/// instance's at `live` and the decider's at `decider`.
pub fn autobrr(pair: &Pair, configuration: &Path, live: &Path, decider: &Path) -> Arc<Autobrr> {
    let autobrr = Arc::new(Autobrr::new(
        (&pair.http, Arc::new(Fixed(DECIDER_BYTE))),
        Places {
            live_at: LIVE_AT.to_owned(),
            live_directory: live.to_path_buf(),
            decider_at: DECIDER_AT.to_owned(),
            decider_directory: decider.to_path_buf(),
            reached_at: REACHED_AT.to_owned(),
        },
        configuration,
        KEY.to_owned(),
    ));
    *pair
        .decider
        .decided
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(autobrr.decided());
    autobrr
}

/// A rig: its directories, the simulated pair and the adapter on it.
pub struct Rig {
    pub _directory: Directory,
    pub configuration: PathBuf,
    pub live_directory: PathBuf,
    pub decider_directory: PathBuf,
    pub pair: Pair,
    pub autobrr: Arc<Autobrr>,
}

impl Rig {
    /// A rig whose live instance is as the operator set it up, with `parts` in the
    /// upstream's credential.
    pub fn new(parts: &[(&str, &str)]) -> Self {
        let directory = Directory::new();
        let configuration = directory.within("adapter");
        let live_directory = directory.within("autobrr");
        let decider_directory = directory.within("decider");
        credential(&configuration, parts);
        let pair = Pair::new(&decider_directory);
        operators(&pair.live);
        let autobrr = autobrr(&pair, &configuration, &live_directory, &decider_directory);
        Self {
            _directory: directory,
            configuration,
            live_directory,
            decider_directory,
            pair,
            autobrr,
        }
    }
}
