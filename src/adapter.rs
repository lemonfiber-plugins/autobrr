//! What this adapter says it is, and every route it answers: the contract the core asks,
//! and the calls the decider makes back.

use std::sync::Arc;

use axum::Router;
use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::release;
use lemonfiber_contract::Spoken;

use crate::autobrr::{decided, limits, Autobrr, Places};

/// Where autobrr's configuration directory is, in the adapter's container, which the
/// adapter shares.
pub const ADDRESS: &str = "/autobrr";

/// Where the decider's configuration directory is, in the adapter's container.
pub const REHEARSAL: &str = "/decider";

/// Where autobrr answers, by its service id and the port it listens on.
pub const UPSTREAM_AT: &str = "http://autobrr:7474";

/// Where the decider answers, by its service id and the port it listens on.
pub const DECIDER_AT: &str = "http://autobrr-decider:7474";

/// Where the decider reaches the adapter, by its service id and the port it listens on.
pub const REACHED_AT: &str = "http://autobrr-adapter:8080";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "autobrr";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// Where each autobrr answers and keeps its configuration, the live one's directory at
/// `upstream`.
#[must_use]
pub fn places(upstream: &str) -> Places {
    Places {
        live_at: UPSTREAM_AT.to_owned(),
        live_directory: upstream.into(),
        decider_at: DECIDER_AT.to_owned(),
        decider_directory: REHEARSAL.into(),
        reached_at: REACHED_AT.to_owned(),
    }
}

/// The minor of `release.announce` this adapter knows every operation and field up to.
const RELEASE_ANNOUNCE_MINOR: u32 = 1;

/// Each contract this adapter speaks, offering every operation of it.
const SPEAKS: &[Spoken] = &[release::announce::speaking(RELEASE_ANNOUNCE_MINOR)];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contract, served from `autobrr` under `key`, ready while autobrr answers.
#[must_use]
pub fn kit(key: String, autobrr: Arc<Autobrr>) -> Kit {
    let asked = Arc::clone(&autobrr);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(release::announce::served(autobrr))
}

/// Every route: the contract under `key`, the calls back `autobrr` hears, and the one a
/// filter lemonfiber made asks on before a grab.
pub fn router(key: String, autobrr: Arc<Autobrr>) -> Router {
    let heard = autobrr.decided();
    let caps = autobrr.limits();
    kit(key, autobrr)
        .router()
        .merge(decided::router(heard))
        .merge(limits::router(caps))
}

#[cfg(test)]
mod tests;
