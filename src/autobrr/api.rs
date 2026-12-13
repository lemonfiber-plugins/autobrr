//! One autobrr, asked over its API with a key the adapter makes for itself.
//!
//! autobrr answers its API to a key it made, and makes one only for a signed-in user. The
//! adapter signs in with the account lemonfiber minted, onboarding it where autobrr has
//! no user yet, puts away every key it made before, makes one with only the scopes it
//! asks with, and holds it in memory. A key autobrr no longer takes is made again, once.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lemonfiber_ports::http::{Http, Method, Request, Response};
use lemonfiber_ports::service::Failure;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use super::wire::Made;

/// The header autobrr takes its key in.
const KEY_HEADER: &str = "X-API-Token";

/// What every key the adapter makes is named, so it can put away those it made before.
pub const KEY_NAME: &str = "lemonfiber";

/// The part of `upstream.json` holding the account autobrr is signed in to with.
pub const USERNAME: &str = "username";

/// The part of `upstream.json` holding that account's password.
pub const PASSWORD: &str = "password";

/// The longest any one request to autobrr is waited for.
const DEADLINE: Duration = Duration::from_secs(20);

/// One autobrr: where it answers, what it is called in a failure, and the scopes the
/// adapter's key on it holds.
#[derive(Debug, Clone)]
pub struct Instance {
    /// Where it answers.
    pub at: String,
    /// What a failure names it.
    pub service: &'static str,
    /// The scopes the adapter's key holds.
    pub scopes: &'static [&'static str],
}

/// One autobrr, asked over its API.
pub struct Api {
    instance: Instance,
    http: Arc<dyn Http>,
    configuration: PathBuf,
    key: Mutex<Option<String>>,
}

impl Api {
    /// `instance`, asked through `http`, signed in to with the account `upstream.json`
    /// holds in the adapter's configuration directory at `configuration`.
    #[must_use]
    pub fn new(instance: Instance, http: Arc<dyn Http>, configuration: &Path) -> Self {
        Self {
            instance,
            http,
            configuration: configuration.to_path_buf(),
            key: Mutex::new(None),
        }
    }

    /// What a failure names this autobrr.
    #[must_use]
    pub fn service(&self) -> &'static str {
        self.instance.service
    }

    /// Whether it answers its liveness probe.
    pub async fn answers(&self) -> bool {
        self.sent(Method::Get, "/api/healthz/liveness", Vec::new(), None)
            .await
            .is_ok_and(|answer| answer.is_success())
    }

    /// What it answers at `path`, read as `T`.
    ///
    /// # Errors
    ///
    /// [`Failure`] where it does not answer, refuses, or answers unreadably.
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        let answer = self.keyed(Method::Get, path, None).await?;
        self.read(&answer)
    }

    /// Ask it `method` at `path` with `body`, keyed, and read a success as `T`.
    ///
    /// # Errors
    ///
    /// [`Failure`] where it does not answer, refuses, or answers unreadably.
    pub async fn ask<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<T, Failure> {
        let answer = self.keyed(method, path, Some(body.to_string())).await?;
        self.read(&answer)
    }

    /// Ask it `method` at `path` with `body`, keyed, where nothing is read back.
    ///
    /// # Errors
    ///
    /// [`Failure`] where it does not answer or refuses.
    pub async fn tell(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(), Failure> {
        self.keyed(method, path, body.map(Value::to_string))
            .await
            .map(|_| ())
    }

    /// Ask it `method` at `path` with `body`, keyed, and answer whatever it answered,
    /// a refusal included.
    ///
    /// # Errors
    ///
    /// [`Failure`] where it does not answer, or will not take the key it is asked with.
    pub async fn answered(
        &self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Response, Failure> {
        self.with_key(method, path, Some(body.to_string())).await
    }

    fn read<T: DeserializeOwned>(&self, answer: &Response) -> Result<T, Failure> {
        serde_json::from_str(&answer.body)
            .map_err(|why| self.refused(&format!("it answered what is not read: {why}")))
    }

    /// Ask with the key, a refusal a failure.
    async fn keyed(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        let answer = self.with_key(method, path, body).await?;
        if answer.is_success() {
            Ok(answer)
        } else {
            Err(self.answered_with(&answer))
        }
    }

    /// Ask with the key held, made again once where autobrr no longer takes it.
    async fn with_key(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        let held = self.key.lock().await.clone();
        let key = match held {
            Some(key) => key,
            None => self.made(None).await?,
        };
        let answer = self.with(method, path, body.clone(), &key).await?;
        if !refuses(&answer) {
            return Ok(answer);
        }
        let key = self.made(Some(&key)).await?;
        let answer = self.with(method, path, body, &key).await?;
        if refuses(&answer) {
            Err(self.unauthorised())
        } else {
            Ok(answer)
        }
    }

    async fn with(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
        key: &str,
    ) -> Result<Response, Failure> {
        self.sent(
            method,
            path,
            vec![
                (KEY_HEADER.to_owned(), key.to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ],
            body,
        )
        .await
    }

    /// A key made for the adapter alone, held from now on: signed in with the minted
    /// account, onboarding it first where autobrr has no user, every key made before
    /// put away. Where another call made one since `stale` was refused, that one.
    async fn made(&self, stale: Option<&str>) -> Result<String, Failure> {
        let mut held = self.key.lock().await;
        if let Some(key) = held.as_ref().filter(|key| Some(key.as_str()) != stale) {
            return Ok(key.clone());
        }
        let (username, password) = self.account()?;
        let account = json!({ "username": username, "password": password });
        let onboarding = self
            .sent(Method::Get, "/api/auth/onboard", Vec::new(), None)
            .await?;
        if onboarding.status == 204 {
            let onboarded = self
                .sent(
                    Method::Post,
                    "/api/auth/onboard",
                    json_headers(),
                    Some(account.to_string()),
                )
                .await?;
            if !onboarded.is_success() {
                return Err(self.answered_with(&onboarded));
            }
        }
        let signed_in = self
            .sent(
                Method::Post,
                "/api/auth/login",
                json_headers(),
                Some(account.to_string()),
            )
            .await?;
        if !signed_in.is_success() {
            return Err(self.answered_with(&signed_in));
        }
        let mut session = json_headers();
        session.push(("Cookie".to_owned(), cookies(&signed_in)));
        self.put_away(&session).await?;
        let making = json!({ "name": KEY_NAME, "scopes": self.instance.scopes });
        let answer = self
            .sent(Method::Post, "/api/keys", session, Some(making.to_string()))
            .await?;
        if !answer.is_success() {
            return Err(self.answered_with(&answer));
        }
        let made: Made = self.read(&answer)?;
        *held = Some(made.key.clone());
        Ok(made.key)
    }

    /// Put away every key named [`KEY_NAME`], signed in with `session`.
    async fn put_away(&self, session: &[(String, String)]) -> Result<(), Failure> {
        let listed = self
            .sent(Method::Get, "/api/keys", session.to_vec(), None)
            .await?;
        if !listed.is_success() {
            return Err(self.answered_with(&listed));
        }
        let keys: Vec<Value> = self.read(&listed)?;
        for id in keys
            .iter()
            .filter(|key| key.get("name").and_then(Value::as_str) == Some(KEY_NAME))
            .filter_map(|key| key.get("id").and_then(Value::as_i64))
        {
            self.sent(
                Method::Delete,
                &format!("/api/keys/{id}"),
                session.to_vec(),
                None,
            )
            .await?;
        }
        Ok(())
    }

    /// The account lemonfiber minted, as the core last wrote it.
    fn account(&self) -> Result<(String, String), Failure> {
        let parts = lemonfiber_adapter_kit::upstream_in(&self.configuration)
            .map_err(|_| self.unauthorised())?;
        let part = |name: &str| {
            parts
                .get(name)
                .filter(|value| !value.is_empty())
                .cloned()
                .ok_or_else(|| self.unauthorised())
        };
        Ok((part(USERNAME)?, part(PASSWORD)?))
    }

    async fn sent(
        &self,
        method: Method,
        path: &str,
        headers: Vec<(String, String)>,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        self.http
            .send(&Request {
                method,
                url: format!("{}{path}", self.instance.at),
                headers,
                body,
                pinned: None,
                deadline: Some(DEADLINE),
            })
            .await
            .map_err(|_| Failure::Unavailable {
                service: self.instance.service.to_owned(),
            })
    }

    /// What answering `answer` comes to as a failure.
    fn answered_with(&self, answer: &Response) -> Failure {
        if refuses(answer) {
            return self.unauthorised();
        }
        let said = serde_json::from_str::<Value>(&answer.body)
            .ok()
            .and_then(|said| {
                said.get("message")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("it answered {}", answer.status));
        self.refused(&said)
    }

    /// A refusal saying `detail`.
    #[must_use]
    pub fn refused(&self, detail: &str) -> Failure {
        Failure::Refused {
            service: self.instance.service.to_owned(),
            detail: detail.to_owned(),
        }
    }

    fn unauthorised(&self) -> Failure {
        Failure::Unauthorised {
            service: self.instance.service.to_owned(),
        }
    }
}

/// Whether autobrr refused the key or the account.
fn refuses(answer: &Response) -> bool {
    matches!(answer.status, 401 | 403)
}

fn json_headers() -> Vec<(String, String)> {
    vec![("Content-Type".to_owned(), "application/json".to_owned())]
}

/// Every cookie a sign-in set, as one `Cookie` header carries them back.
fn cookies(answer: &Response) -> String {
    answer
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .filter_map(|(_, value)| value.split(';').next())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests;
