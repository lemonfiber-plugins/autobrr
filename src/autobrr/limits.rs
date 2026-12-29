//! The caps of the filters lemonfiber made, held exactly: each such filter asks the
//! adapter before a grab, and nothing is grabbed without its yes.
//!
//! autobrr counts a filter's grabs before it notes the one it is about to make, and
//! handles each announcement apart from the others, so matches of one moment each see
//! room. The adapter decides one call at a time and keeps each place before it says yes, so
//! a restart forgets none. A call it cannot decide in time, or cannot keep the count of, is
//! answered no.
//!
//! A call proves itself with the minted token in its path. Its body is the release's name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::{DefaultBodyLimit, Path as Segments, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::Router;
use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::service::Failure;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use super::counted::{Cap, Counted, Logged};
use super::{instant, token};

/// Where a filter asks, on the adapter, before the token and the filter.
pub const PATH: &str = "/lemonfiber/autobrr/limit";

/// The part of `upstream.json` holding the token the calls prove themselves with.
pub const TOKEN: &str = "limit_token";

/// The file the counts are kept in, in the adapter's configuration directory.
pub const FILE: &str = "limits.json";

/// The mode it is written with: the owner's alone.
const MODE: u32 = 0o600;

/// The longest a call waits for its answer.
pub const BOUND: Duration = Duration::from_secs(30);

/// The most bytes of a release's name a call carries.
pub const LONGEST: usize = 4096;

/// What a call is answered where the filter may grab.
pub const YES: StatusCode = StatusCode::OK;

/// What it is answered where it may not.
pub const NO: StatusCode = StatusCode::CONFLICT;

/// autobrr's log of what each filter matched.
#[async_trait]
pub trait Log: Send + Sync {
    /// What it says of each release the filter lemonfiber keeps as `filter` matched, as far
    /// back as `since`, in whole Unix seconds.
    ///
    /// # Errors
    ///
    /// [`Failure`] where it cannot be read.
    async fn matched(&self, filter: &str, since: i64) -> Result<Vec<Logged>, Failure>;
}

/// One filter's cap and what is counted under it, none where nothing was kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Limited {
    cap: Cap,
    #[serde(default)]
    counted: Option<Counted>,
}

/// Every filter that asks, by the id the core gave it.
type Book = BTreeMap<String, Limited>;

/// The caps held.
pub struct Limits {
    configuration: PathBuf,
    directory: Shared,
    log: Arc<dyn Log>,
    book: Mutex<Option<Book>>,
}

impl Limits {
    /// The caps kept in `configuration`, the adapter's own directory, counted anew from
    /// `log` where nothing is kept.
    #[must_use]
    pub fn kept_in(configuration: &Path, log: Arc<dyn Log>) -> Self {
        Self {
            configuration: configuration.to_path_buf(),
            directory: Shared::at(configuration),
            log,
            book: Mutex::new(None),
        }
    }

    /// Hold exactly `caps`, each by its filter's id, keeping what is counted under those
    /// held already.
    ///
    /// # Errors
    ///
    /// [`Unshared`] where they cannot be kept.
    pub async fn hold(&self, caps: &BTreeMap<String, Cap>) -> Result<(), Unshared> {
        let mut held = self.book.lock().await;
        let mut before = self.read(held.as_ref()).await?;
        let book: Book = caps
            .iter()
            .map(|(filter, cap)| {
                let counted = before.remove(filter).and_then(|limited| limited.counted);
                (filter.clone(), Limited { cap: *cap, counted })
            })
            .collect();
        self.write(&book).await?;
        *held = Some(book);
        Ok(())
    }

    /// Whether the filter `filter` may grab `release` now, its place kept where it may. A
    /// decision outlives a caller that stops waiting, so a place it gives is always kept.
    pub async fn admits(self: &Arc<Self>, filter: &str, release: &str) -> bool {
        let limits = Arc::clone(self);
        let (filter, release) = (filter.to_owned(), release.to_owned());
        let deciding =
            tokio::spawn(async move { limits.decided(&filter, &release, instant::now()).await });
        matches!(tokio::time::timeout(BOUND, deciding).await, Ok(Ok(true)))
    }

    async fn decided(&self, filter: &str, release: &str, now: i64) -> bool {
        let mut held = self.book.lock().await;
        let Ok(mut book) = self.read(held.as_ref()).await else {
            return false;
        };
        let Some(limited) = book.get_mut(filter) else {
            return false;
        };
        let cap = limited.cap;
        let mut counted = match limited.counted.take() {
            Some(counted) => counted,
            None => match self.log.matched(filter, cap.since(now)).await {
                Ok(logged) => Counted::anew(&logged),
                Err(_) => return false,
            },
        };
        counted.expire(cap, now);
        if !counted.has_room(cap) {
            if let Ok(logged) = self.log.matched(filter, cap.since(now)).await {
                counted.take_back(&logged);
            }
        }
        let admitted = counted.has_room(cap);
        if admitted {
            counted.give(release, now);
        }
        limited.counted = Some(counted);
        if self.write(&book).await.is_err() {
            return false;
        }
        *held = Some(book);
        admitted
    }

    /// The book `held` in memory, or as last kept, an empty one where none is.
    async fn read(&self, held: Option<&Book>) -> Result<Book, Unshared> {
        if let Some(book) = held {
            return Ok(book.clone());
        }
        let written = self.directory.read(&SharedName::new(FILE)?).await?;
        Ok(written
            .and_then(|written| serde_json::from_slice(&written).ok())
            .unwrap_or_default())
    }

    async fn write(&self, book: &Book) -> Result<(), Unshared> {
        let written = serde_json::to_vec(book).unwrap_or_default();
        self.directory
            .write(&SharedName::new(FILE)?, written, MODE)
            .await
    }
}

/// The route a filter asks on.
pub fn router(limits: Arc<Limits>) -> Router {
    Router::new()
        .route(&format!("{PATH}/{{token}}/{{filter}}"), post(asked))
        .layer(DefaultBodyLimit::max(LONGEST))
        .with_state(limits)
}

async fn asked(
    State(limits): State<Arc<Limits>>,
    Segments((given, filter)): Segments<(String, String)>,
    release: String,
) -> StatusCode {
    if !token::proves(&limits.configuration, TOKEN, &given) {
        return StatusCode::NOT_FOUND;
    }
    if !release.trim().is_empty() && limits.admits(&filter, &release).await {
        YES
    } else {
        NO
    }
}

#[cfg(test)]
mod tests;
