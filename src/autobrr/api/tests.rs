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
        let _alike = [&got, &want];
        assert_eq!(format!("{:?}", got), format!("{:?}", want) $(, $($said)*)?)
    }};
}

fn api(http: Arc<dyn Http>, directory: &Directory) -> Api {
    Api::new(
        Instance {
            at: LIVE_AT.to_owned(),
            service: "autobrr",
            scopes: &["filters:read"],
            account: Account::Minted,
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
    credential(directory.path(), &[("password", "")]);
    let unset: Result<Value, Failure> = api(Fake::always(Answer::reply(204, "")), &directory)
        .get("/api/filters")
        .await;
    same!(
        unset,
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
async fn a_refusal_quoting_an_address_says_only_its_scheme_and_host() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let said = "{\"message\":\"could not reach http://fake-user:fake-secret@qbittorrent:8080/add?passkey=fake-key\"}";
    let http = Fake::by_path(vec![
        ("/api/auth/onboard", Answer::reply(204, "")),
        ("/api/auth/login", Answer::reply(500, said)),
    ]);
    let refused: Result<Value, Failure> = api(http, &directory).get("/api/filters").await;
    let Err(Failure::Refused { detail, .. }) = refused else {
        unreachable!("{refused:?}");
    };
    assert_eq!(detail, "could not reach http://…@qbittorrent:8080/…");
}

#[tokio::test]
async fn an_account_the_adapter_cannot_make_for_want_of_randomness_is_refused() {
    let directory = Directory::new();
    let made = Api::new(
        Instance {
            at: LIVE_AT.to_owned(),
            service: "autobrr-decider",
            scopes: &["filters:write"],
            account: Account::Made {
                file: "made.json",
                random: Arc::new(crate::autobrr::testing::Exhausted),
            },
        },
        Fake::always(Answer::reply(204, "")),
        directory.path(),
    );
    let refused: Result<Value, Failure> = made.get("/api/filters").await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("no randomness"))
    );
    assert!(!directory.path().join("made.json").exists());
}

fn made_in(directory: &Directory) -> Api {
    Api::new(
        Instance {
            at: LIVE_AT.to_owned(),
            service: "autobrr-decider",
            scopes: &["filters:write"],
            account: Account::Made {
                file: "made.json",
                random: Arc::new(crate::autobrr::testing::Fixed(1)),
            },
        },
        Fake::always(Answer::reply(204, "")),
        directory.path(),
    )
}

#[tokio::test]
async fn a_kept_account_that_cannot_be_read_or_kept_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let directory = Directory::new();
    let kept = directory.path().join("made.json");
    assert!(std::fs::create_dir(&kept).is_ok());
    let unread: Result<Value, Failure> = made_in(&directory).get("/api/filters").await;
    assert!(
        matches!(unread, Err(Failure::Refused { detail, .. }) if detail.starts_with("its account could not be read"))
    );
    assert!(std::fs::remove_dir(&kept).is_ok());
    let shut = std::fs::Permissions::from_mode(0o500);
    assert!(std::fs::set_permissions(directory.path(), shut).is_ok());
    let unkept: Result<Value, Failure> = made_in(&directory).get("/api/filters").await;
    let open = std::fs::Permissions::from_mode(0o700);
    assert!(std::fs::set_permissions(directory.path(), open).is_ok());
    assert!(
        matches!(unkept, Err(Failure::Refused { detail, .. }) if detail.starts_with("its account could not be kept"))
    );
}

#[tokio::test]
async fn a_kept_account_the_adapter_did_not_write_is_refused_and_kept() {
    let directory = Directory::new();
    let kept = directory.path().join("made.json");
    assert!(std::fs::write(&kept, "not an account").is_ok());
    let refused: Result<Value, Failure> = made_in(&directory).get("/api/filters").await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("not one the adapter wrote"))
    );
    assert_eq!(
        std::fs::read_to_string(&kept).ok().as_deref(),
        Some("not an account")
    );
}

#[tokio::test]
async fn an_answer_that_is_not_what_was_asked_for_is_refused() {
    let rig = Rig::new(&[]);
    let unread: Result<Vec<String>, Failure> = rig.autobrr.live.get("/api/healthz/liveness").await;
    assert!(matches!(unread, Err(Failure::Refused { .. })));
}

fn refused_with(detail: &str) -> Result<Value, Failure> {
    Err(Failure::Refused {
        service: "autobrr".to_owned(),
        detail: detail.to_owned(),
    })
}

#[tokio::test]
async fn an_onboarding_autobrr_refuses_is_refused_in_its_words() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let http = Fake::by_path_in_turn(vec![(
        "/api/auth/onboard",
        vec![
            Answer::reply(204, ""),
            Answer::reply(500, "{\"message\":\"onboarding is shut\"}"),
        ],
    )]);
    same!(
        api(http, &directory).get("/api/filters").await,
        refused_with("onboarding is shut")
    );
}

#[tokio::test]
async fn keys_autobrr_will_not_list_or_make_are_refused_in_its_words() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let signed_in = || {
        vec![
            ("/api/auth/onboard", Answer::reply(503, "")),
            ("/api/auth/login", Answer::reply(204, "")),
        ]
    };
    let mut unlisted = signed_in();
    unlisted.push((
        "/api/keys",
        Answer::reply(500, "{\"message\":\"the keys are unreadable\"}"),
    ));
    same!(
        api(Fake::by_path(unlisted), &directory)
            .get("/api/filters")
            .await,
        refused_with("the keys are unreadable")
    );
    let unmade = Fake::by_path_in_turn(vec![
        ("/api/auth/onboard", vec![Answer::reply(503, "")]),
        ("/api/auth/login", vec![Answer::reply(204, "")]),
        (
            "/api/keys",
            vec![
                Answer::reply(200, "[]"),
                Answer::reply(500, "{\"message\":\"no key is made\"}"),
            ],
        ),
    ]);
    same!(
        api(unmade, &directory).get("/api/filters").await,
        refused_with("no key is made")
    );
}

#[tokio::test]
async fn a_key_autobrr_refuses_even_made_again_is_unauthorised() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let made = || Answer::reply(201, "{\"key\":\"fake-made-key\"}");
    let http = Fake::by_path_in_turn(vec![
        (
            "/api/auth/onboard",
            vec![Answer::reply(503, ""), Answer::reply(503, "")],
        ),
        (
            "/api/auth/login",
            vec![Answer::reply(204, ""), Answer::reply(204, "")],
        ),
        (
            "/api/keys",
            vec![
                Answer::reply(200, "[]"),
                made(),
                Answer::reply(200, "[]"),
                made(),
            ],
        ),
        (
            "/api/filters",
            vec![Answer::reply(403, ""), Answer::reply(401, "")],
        ),
    ]);
    same!(
        api(http, &directory).get::<Value>("/api/filters").await,
        Err(Failure::Unauthorised {
            service: "autobrr".to_owned()
        })
    );
}

#[tokio::test]
async fn a_key_made_since_another_was_refused_is_the_one_held() {
    let rig = Rig::new(&[]);
    let _: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    let made = |rig: &Rig| {
        rig.pair
            .live
            .asked()
            .iter()
            .filter(|(method, path, _)| *method == Method::Post && path == "/api/keys")
            .count()
    };
    let before = made(&rig);
    assert!(rig
        .autobrr
        .live
        .made(Some("a-key-refused-before"))
        .await
        .is_ok());
    assert_eq!(made(&rig), before);
}

#[tokio::test]
async fn an_adapter_that_leaves_puts_its_key_away_and_makes_another_when_it_asks_again() {
    let rig = Rig::new(&[]);
    assert!(rig.autobrr.live.leave().await.is_ok());
    assert!(rig.pair.live.asked().is_empty());
    let _: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    assert_eq!(rig.pair.live.held().keys.len(), 1);
    assert!(rig.autobrr.leave().await.is_ok());
    assert!(rig.pair.live.held().keys.is_empty());
    let again: Result<Value, Failure> = rig.autobrr.live.get("/api/filters").await;
    assert!(again.is_ok());
    assert_eq!(rig.pair.live.held().keys.len(), 1);
}

#[tokio::test]
async fn a_key_autobrr_will_not_put_away_is_refused_in_its_words_and_one_gone_already_is_not() {
    let directory = Directory::new();
    credential(directory.path(), &[]);
    let holding_one = |away: Answer| {
        Fake::by_route(vec![
            (Method::Get, "/api/auth/onboard", Answer::reply(503, "")),
            (Method::Post, "/api/auth/login", Answer::reply(204, "")),
            (Method::Delete, "/api/keys/7", away),
            (
                Method::Get,
                "/api/keys",
                Answer::reply(200, "[{\"id\":7,\"name\":\"lemonfiber\"}]"),
            ),
            (
                Method::Post,
                "/api/keys",
                Answer::reply(201, "{\"key\":\"fake-made-key\"}"),
            ),
            (Method::Get, "/api/filters", Answer::reply(200, "[]")),
        ])
    };
    let kept = holding_one(Answer::reply(500, "{\"message\":\"the key is kept\"}"));
    same!(
        api(kept, &directory).get("/api/filters").await,
        refused_with("the key is kept")
    );
    let gone = api(holding_one(Answer::reply(404, "")), &directory);
    let filters: Result<Value, Failure> = gone.get("/api/filters").await;
    assert!(filters.is_ok());
    assert!(gone.leave().await.is_ok());
}
