use axum::body::Body;
use axum::http::{Request, StatusCode};
use lemonfiber_adapter_kit::testing::unborne;
use lemonfiber_contract::adapter::{about_path, ready_path};
use lemonfiber_fixtures::http::Fake;
use tower::ServiceExt as _;

use super::*;
use crate::autobrr::testing::{autobrr, Rig, KEY};

#[test]
fn it_speaks_release_announce_in_front_of_autobrr_at_its_pinned_release() {
    let about = about();
    assert_eq!(about.upstream, "autobrr");
    assert_eq!(about.speaks, vec!["release.announce@1.1".to_owned()]);
    assert_eq!(about.releases[0].version, RELEASE);
    assert!(DIGEST.starts_with("sha256:"));
}

#[tokio::test(start_paused = true)]
async fn it_answers_every_operation_it_says_it_offers_and_no_other() {
    let mut rig = Rig::new(&[]);
    rig.pair.http = Fake::silent();
    let unanswered = autobrr(
        &rig.pair,
        &rig.configuration,
        &rig.live_directory,
        &rig.decider_directory,
    );

    assert_eq!(
        unborne(&kit(KEY.to_owned(), unanswered), &[]).await,
        Vec::<String>::new()
    );
}

#[test]
fn the_live_instances_directory_is_where_the_core_mounts_it() {
    let places = places("/autobrr");
    assert_eq!(places.live_directory, std::path::Path::new(ADDRESS));
    assert_eq!(places.decider_directory, std::path::Path::new(REHEARSAL));
}

#[tokio::test]
async fn the_contract_is_answered_under_the_key_and_the_decider_is_heard_beside_it() {
    let rig = Rig::new(&[]);
    let routes = router(KEY.to_owned(), std::sync::Arc::clone(&rig.autobrr));
    let asked = |request: Result<Request<Body>, _>| {
        let routes = routes.clone();
        async move {
            match request {
                Ok(request) => routes
                    .oneshot(request)
                    .await
                    .map_or(StatusCode::IM_A_TEAPOT, |answer| answer.status()),
                Err(_) => StatusCode::IM_A_TEAPOT,
            }
        }
    };
    let keyed = Request::get(about_path())
        .header("authorization", format!("Bearer {KEY}"))
        .body(Body::empty());
    assert_eq!(asked(keyed).await, StatusCode::OK);
    let ready = Request::get(ready_path())
        .header("authorization", format!("Bearer {KEY}"))
        .body(Body::empty());
    assert_eq!(asked(ready).await, StatusCode::OK);
    assert_eq!(
        asked(Request::get(about_path()).body(Body::empty())).await,
        StatusCode::UNAUTHORIZED
    );
    let called = Request::post(format!(
        "{}/fake-decided-token/0",
        crate::autobrr::decided::PATH
    ))
    .body(Body::empty());
    assert_eq!(asked(called).await, StatusCode::NOT_FOUND);
}
