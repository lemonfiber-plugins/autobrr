//! The calls the decider makes back to the adapter: each filter it holds, its actions
//! replaced by one webhook to the adapter naming the filter by its place in the mirror,
//! calls back when it catches a line.
//!
//! A call proves itself with the minted token in its path, compared in constant time
//! before anything else is read, and is heard only while a replay waits for it; any
//! other is answered as though nothing were there. Its body is never read.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{Path as Segments, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::Router;
use tokio::sync::Notify;

/// Where the decider calls back, on the adapter, before the token and the filter.
pub const PATH: &str = "/lemonfiber/autobrr/decided";

/// The part of `upstream.json` holding the token the decider's calls prove themselves
/// with.
pub const TOKEN: &str = "decided_token";

/// The filters the decider called back for while a replay waited, by their place in the
/// mirror, in the order it called.
#[derive(Default)]
struct Waiting {
    open: bool,
    called: Vec<usize>,
}

/// The decider's calls, heard for one replay at a time.
pub struct Decided {
    configuration: PathBuf,
    waiting: Mutex<Waiting>,
    told: Notify,
}

impl Decided {
    /// Calls proved by the token `upstream.json` in `configuration` holds.
    #[must_use]
    pub fn proved_in(configuration: &Path) -> Self {
        Self {
            configuration: configuration.to_path_buf(),
            waiting: Mutex::new(Waiting::default()),
            told: Notify::new(),
        }
    }

    /// The token the decider's calls carry, as the core last wrote it, or none.
    #[must_use]
    pub fn token(&self) -> Option<String> {
        lemonfiber_adapter_kit::upstream_in(&self.configuration)
            .ok()
            .and_then(|mut parts| parts.remove(TOKEN))
            .filter(|token| !token.is_empty())
    }

    /// Start hearing calls for a replay, none heard before it kept.
    pub fn open(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        *waiting = Waiting {
            open: true,
            called: Vec::new(),
        };
    }

    /// Stop hearing calls, answering those heard.
    pub fn close(&self) -> Vec<usize> {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.open = false;
        std::mem::take(&mut waiting.called)
    }

    /// The filters called back for so far.
    #[must_use]
    pub fn called(&self) -> Vec<usize> {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .called
            .clone()
    }

    /// Wait until a call is heard, or `within` passes.
    pub async fn told_within(&self, within: std::time::Duration) {
        let _ = tokio::time::timeout(within, self.told.notified()).await;
    }

    /// Hear a call for the filter at `place`, carrying `token`; whether it was heard.
    pub fn heard(&self, token: &str, place: usize) -> bool {
        let Some(mine) = self.token() else {
            return false;
        };
        if !lemonfiber_adapter_kit::same_secret(&mine, token) {
            return false;
        }
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if !waiting.open {
            return false;
        }
        waiting.called.push(place);
        drop(waiting);
        self.told.notify_waiters();
        true
    }
}

/// The route the decider calls back on.
pub fn router(decided: Arc<Decided>) -> Router {
    Router::new()
        .route(&format!("{PATH}/{{token}}/{{place}}"), post(called))
        .with_state(decided)
}

async fn called(
    State(decided): State<Arc<Decided>>,
    Segments((token, place)): Segments<(String, String)>,
) -> StatusCode {
    let heard = place
        .parse::<usize>()
        .is_ok_and(|place| decided.heard(&token, place));
    if heard {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

#[cfg(test)]
mod tests;
