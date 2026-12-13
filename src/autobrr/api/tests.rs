use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Http;
use serde_json::Value;

use super::*;
use crate::autobrr::testing::{credential, Directory, Rig, LIVE_AT};

macro_rules! same {
    ($got:expr, $want:expr $(, $($said:tt)*)?) => {{
        let got: Result<_, Failure> = $got;
        let want: Result<_, Failure> = $want;
        let mut pair = [&got, &want];
        pair.swap(0, 1);
        assert_eq!(format!("{:?}", got), format!("{:?}", want) $(, $($said)*)?)
    }};
}

fn api(http: Arc<dyn Http>, directory: &Directory) -> Api {
    Api::new(
        Instance {
            at: LIVE_AT.to_owned(),
            service: "autobrr",
            scopes: &["filters:read"],
        },
        http,
        directory.path(),
    )
}

#[tokio::test]
async fn a_fresh_autobrr_is_onboarded_with_the_minted_account_and_keyed_once() {
    let rig = Rig::new(&[]);
    rig.pair.live.held().onboarded = false;
    let filters: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    assert!(filters.is_ok());
    let _: Result<Value, Failure> = rig.autobrr.live.get("/api/irc").await;
    let asked = rig.pair.live.asked();
    let onboarded = asked
        .iter()
        .filter(|(_, path, _)| path == "/api/auth/onboard")
        .count();
    let made = asked
        .iter()
        .filter(|(method, path, _)| *method == Method::Post && path == "/api/keys")
        .count();
    assert_eq!((onboarded, made), (2, 1));
}

#[tokio::test]
async fn a_key_autobrr_no_longer_takes_is_made_again_and_the_old_put_away() {
    let rig = Rig::new(&[]);
    let _: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    rig.pair.live.held().keys.clear();
    let again: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    assert!(again.is_ok());
    assert_eq!(rig.pair.live.held().keys.len(), 1);
}

#[tokio::test]
async fn an_account_autobrr_refuses_or_none_written_is_unauthorised() {
    let rig = Rig::new(&[("password", "not-the-password")]);
    let refused: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    same!(
        refused,
        Err(Failure::Unauthorised {
            service: "autobrr".to_owned()
        })
    );
    let directory = Directory::new();
    let refused: Result<Value, Failure> = api(Fake::always(Answer::reply(204, "")), &directory)
        .get("/api/filters")
        .await;
    same!(
        refused,
        Err(Failure::Unauthorised {
            service: "autobrr".to_owned()
        })
    );
}

#[tokio::test]
async fn an_autobrr_that_does_not_answer_is_unavailable() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let api = api(Fake::silent(), &directory);
    assert!(!api.answers().await);
    let refused: Result<Value, Failure> = api.get("/api/filters").await;
    same!(
        refused,
        Err(Failure::Unavailable {
            service: "autobrr".to_owned()
        })
    );
}

#[tokio::test]
async fn a_refusal_says_autobrrs_own_message_or_its_status() {
    let rig = Rig::new(&[]);
    let refused = rig
        .autobrr
        .live
        .tell(Method::Post, "/api/nothing", None)
        .await;
    same!(
        refused,
        Err(Failure::Refused {
            service: "autobrr".to_owned(),
            detail: "it answered 404".to_owned()
        })
    );
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let http = Fake::by_path(vec![
        ("/api/auth/onboard", Answer::reply(204, "")),
        (
            "/api/auth/login",
            Answer::reply(500, "{\"message\":\"the database is locked\"}"),
        ),
    ]);
    let onboarding: Result<Value, Failure> = api(http, &directory).get("/api/filters").await;
    same!(
        onboarding,
        Err(Failure::Refused {
            service: "autobrr".to_owned(),
            detail: "the database is locked".to_owned()
        })
    );
}

#[tokio::test]
async fn an_answer_that_is_not_what_was_asked_for_is_refused() {
    let rig = Rig::new(&[]);
    let unread: Result<Vec<String>, Failure> = rig.autobrr.live.get("/api/healthz/liveness").await;
    assert!(matches!(unread, Err(Failure::Refused { .. })));
}
