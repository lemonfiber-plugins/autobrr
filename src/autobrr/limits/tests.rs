use std::os::unix::fs::PermissionsExt as _;
use std::sync::{Mutex as Told, PoisonError};

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt as _;

use super::*;
use crate::autobrr::testing::{credential, Directory};

const LIMIT_TOKEN: &str = "fake-limit-token";
const FILTER: &str = "a-filter";
const BURST: usize = 20;
const ONE_A_DAY: Cap = Cap {
    grabs: 1,
    window: 86_400,
};

/// A log saying what it is told, or one that cannot be read where it is told nothing.
#[derive(Default)]
struct Said(Told<Option<Vec<Logged>>>);

impl Said {
    fn saying(logged: Vec<Logged>) -> Arc<Self> {
        Arc::new(Self(Told::new(Some(logged))))
    }

    fn says(&self, logged: Vec<Logged>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(logged);
    }
}

#[async_trait]
impl Log for Said {
    async fn matched(&self, _filter: &str, _since: i64) -> Result<Vec<Logged>, Failure> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| Failure::Unavailable {
                service: "autobrr".to_owned(),
            })
    }
}

fn logged(release: &str, refused: bool) -> Logged {
    Logged {
        id: 1,
        release: release.to_owned(),
        at: instant::now() + 1,
        refused,
    }
}

fn limits(directory: &Directory, log: &Arc<Said>) -> Arc<Limits> {
    credential(directory.path(), &[(TOKEN, LIMIT_TOKEN)]);
    let log: Arc<dyn Log> = Arc::<Said>::clone(log);
    Arc::new(Limits::kept_in(directory.path(), log))
}

async fn holding(directory: &Directory, log: &Arc<Said>) -> Arc<Limits> {
    let limits = limits(directory, log);
    let caps = BTreeMap::from([(FILTER.to_owned(), ONE_A_DAY)]);
    assert!(limits.hold(&caps).await.is_ok());
    limits
}

async fn posted(limits: &Arc<Limits>, token: &str, body: &str) -> StatusCode {
    let request =
        Request::post(format!("{PATH}/{token}/{FILTER}")).body(Body::from(body.to_owned()));
    let Ok(request) = request else {
        return StatusCode::IM_A_TEAPOT;
    };
    router(Arc::clone(limits))
        .oneshot(request)
        .await
        .map_or(StatusCode::IM_A_TEAPOT, |answer| answer.status())
}

#[tokio::test]
async fn of_twenty_calls_at_once_under_a_cap_of_one_exactly_one_is_let_through() {
    let directory = Directory::new();
    let limits = holding(&directory, &Said::saying(Vec::new())).await;
    let asking: Vec<_> = (0..BURST)
        .map(|place| {
            let limits = Arc::clone(&limits);
            tokio::spawn(async move { limits.admits(FILTER, &format!("Release {place}")).await })
        })
        .collect();
    let mut admitted = 0;
    for one in asking {
        admitted += usize::from(one.await.unwrap_or_default());
    }
    assert_eq!(admitted, 1);
}

#[tokio::test]
async fn a_place_given_is_still_counted_after_a_restart() {
    let directory = Directory::new();
    let log = Said::saying(Vec::new());
    assert!(holding(&directory, &log).await.admits(FILTER, "one").await);
    assert!(!limits(&directory, &log).admits(FILTER, "two").await);
}

#[tokio::test]
async fn holding_the_caps_again_forgets_no_place_and_drops_a_filter_not_given() {
    let directory = Directory::new();
    let limits = holding(&directory, &Said::saying(Vec::new())).await;
    assert!(limits.admits(FILTER, "one").await);
    let two = Cap {
        grabs: 2,
        ..ONE_A_DAY
    };
    let caps = BTreeMap::from([(FILTER.to_owned(), two)]);
    assert!(limits.hold(&caps).await.is_ok());
    assert!(limits.admits(FILTER, "two").await);
    assert!(!limits.admits(FILTER, "three").await);
    assert!(limits.hold(&BTreeMap::new()).await.is_ok());
    assert!(!limits.admits(FILTER, "four").await);
}

#[tokio::test]
async fn a_full_cap_has_room_again_only_once_the_destination_turned_the_release_down() {
    let directory = Directory::new();
    let log = Said::saying(Vec::new());
    let limits = holding(&directory, &log).await;
    assert!(limits.admits(FILTER, "one").await);
    log.says(vec![logged("one", false)]);
    assert!(!limits.admits(FILTER, "two").await);
    log.says(vec![logged("one", true)]);
    assert!(limits.admits(FILTER, "two").await);
    assert!(!limits.admits(FILTER, "three").await);
}

#[tokio::test]
async fn nothing_kept_is_counted_anew_from_the_log_and_refused_where_it_cannot_be_read() {
    let taken = Directory::new();
    let limits = holding(&taken, &Said::saying(vec![logged("earlier", false)])).await;
    assert!(!limits.admits(FILTER, "one").await);
    let unread = Directory::new();
    let limits = holding(&unread, &Arc::default()).await;
    assert!(!limits.admits(FILTER, "one").await);
}

#[tokio::test]
async fn a_full_cap_whose_log_cannot_be_read_lets_nothing_through() {
    let directory = Directory::new();
    let log = Said::saying(Vec::new());
    assert!(holding(&directory, &log).await.admits(FILTER, "one").await);
    let restarted = limits(&directory, &Arc::default());
    assert!(!restarted.admits(FILTER, "two").await);
}

#[tokio::test]
async fn a_place_that_cannot_be_kept_is_not_given() {
    let directory = Directory::new();
    let limits = holding(&directory, &Said::saying(Vec::new())).await;
    let shut = std::fs::Permissions::from_mode(0o500);
    assert!(std::fs::set_permissions(directory.path(), shut).is_ok());
    let admitted = limits.admits(FILTER, "one").await;
    let open = std::fs::Permissions::from_mode(0o700);
    assert!(std::fs::set_permissions(directory.path(), open).is_ok());
    assert!(!admitted);
    assert!(limits.admits(FILTER, "one").await);
}

#[tokio::test]
async fn a_count_that_cannot_be_read_lets_nothing_through() {
    let directory = Directory::new();
    let log = Said::saying(Vec::new());
    let elsewhere = directory.path().join("elsewhere.json");
    assert!(std::fs::write(&elsewhere, "{}").is_ok());
    assert!(std::os::unix::fs::symlink(&elsewhere, directory.path().join(FILE)).is_ok());
    assert!(!limits(&directory, &log).admits(FILTER, "one").await);
}

#[tokio::test]
async fn a_call_is_answered_yes_then_no_and_with_another_token_as_though_nothing_were_there() {
    let directory = Directory::new();
    let limits = holding(&directory, &Said::saying(Vec::new())).await;
    assert_eq!(
        posted(&limits, "not-the-token", "one").await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(posted(&limits, LIMIT_TOKEN, " ").await, NO);
    assert_ne!(
        posted(&limits, LIMIT_TOKEN, &"a".repeat(LONGEST + 1)).await,
        YES
    );
    assert_eq!(posted(&limits, LIMIT_TOKEN, "one").await, YES);
    assert_eq!(posted(&limits, LIMIT_TOKEN, "two").await, NO);
}
