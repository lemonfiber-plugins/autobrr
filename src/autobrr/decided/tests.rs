use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt as _;

use super::*;
use crate::autobrr::testing::{credential, Directory, TOKEN};

fn decided(directory: &Directory) -> Arc<Decided> {
    credential(directory.path(), &[]);
    Arc::new(Decided::proved_in(directory.path()))
}

async fn posted(decided: &Arc<Decided>, path: &str) -> StatusCode {
    let request = Request::post(path).body(Body::from("{\"release\":\"ignored\"}"));
    let Ok(request) = request else {
        return StatusCode::IM_A_TEAPOT;
    };
    router(Arc::clone(decided))
        .oneshot(request)
        .await
        .map_or(StatusCode::IM_A_TEAPOT, |answer| answer.status())
}

#[tokio::test]
async fn a_call_carrying_the_token_is_heard_only_while_a_replay_waits() {
    let directory = Directory::new();
    let decided = decided(&directory);
    let path = format!("{PATH}/{TOKEN}/1");
    assert_eq!(posted(&decided, &path).await, StatusCode::NOT_FOUND);
    decided.open();
    assert_eq!(posted(&decided, &path).await, StatusCode::NO_CONTENT);
    assert_eq!(decided.called(), vec![1]);
    assert_eq!(decided.close(), vec![1]);
    assert_eq!(posted(&decided, &path).await, StatusCode::NOT_FOUND);
    assert!(decided.called().is_empty());
}

#[tokio::test]
async fn a_call_carrying_another_token_or_no_place_is_not_heard() {
    let directory = Directory::new();
    let decided = decided(&directory);
    decided.open();
    assert_eq!(
        posted(&decided, &format!("{PATH}/not-the-token/1")).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        posted(&decided, &format!("{PATH}/{TOKEN}/first")).await,
        StatusCode::NOT_FOUND
    );
    assert!(decided.called().is_empty());
}

#[tokio::test]
async fn no_call_is_heard_where_no_token_is_written() {
    let directory = Directory::new();
    let decided = Decided::proved_in(directory.path());
    decided.open();
    assert_eq!(decided.token(), None);
    assert!(!decided.heard("", 0));
}

#[tokio::test]
async fn a_replay_waiting_is_woken_by_a_call() {
    let directory = Directory::new();
    let decided = decided(&directory);
    decided.open();
    let waiting = Arc::clone(&decided);
    let woken = tokio::spawn(async move { waiting.told_within(Duration::from_secs(30)).await });
    tokio::task::yield_now().await;
    assert!(decided.heard(TOKEN, 0));
    assert!(tokio::time::timeout(Duration::from_secs(5), woken)
        .await
        .is_ok());
}
