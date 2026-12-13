use std::os::unix::fs::PermissionsExt as _;

use super::*;
use crate::autobrr::testing::Directory;

#[tokio::test]
async fn nothing_is_kept_until_something_is_and_it_is_kept_owner_only() {
    let directory = Directory::new();
    let kept = Kept::in_directory(directory.path());
    assert_eq!(kept.read().await.ok(), Some(Held::default()));
    let mut held = Held::default();
    held.destinations
        .insert("qBittorrent".to_owned(), "digest".to_owned());
    held.keys = "keys".to_owned();
    assert!(kept.write(&held).await.is_ok());
    assert_eq!(kept.read().await.ok(), Some(held));
    let mode = std::fs::metadata(directory.path().join(FILE))
        .map(|meta| meta.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
}

#[tokio::test]
async fn what_cannot_be_read_as_kept_is_nothing_kept() {
    let directory = Directory::new();
    assert!(std::fs::write(directory.path().join(FILE), "not json").is_ok());
    assert_eq!(
        Kept::in_directory(directory.path()).read().await.ok(),
        Some(Held::default())
    );
}

#[tokio::test]
async fn a_link_where_it_is_kept_is_refused_read_and_written_over_never_through() {
    let directory = Directory::new();
    let elsewhere = directory.path().join("elsewhere.json");
    assert!(std::fs::write(&elsewhere, "{}").is_ok());
    assert!(std::os::unix::fs::symlink(&elsewhere, directory.path().join(FILE)).is_ok());
    let kept = Kept::in_directory(directory.path());
    assert!(kept.read().await.is_err());
    assert!(kept.write(&Held::default()).await.is_ok());
    assert_eq!(
        std::fs::read_to_string(&elsewhere).ok().as_deref(),
        Some("{}")
    );
    assert_eq!(kept.read().await.ok(), Some(Held::default()));
}

#[tokio::test]
async fn a_directory_it_cannot_write_in_refuses_keeping() {
    let directory = Directory::new();
    let shut = std::fs::Permissions::from_mode(0o500);
    assert!(std::fs::set_permissions(directory.path(), shut).is_ok());
    let refused = Kept::in_directory(directory.path())
        .write(&Held::default())
        .await;
    let open = std::fs::Permissions::from_mode(0o700);
    assert!(std::fs::set_permissions(directory.path(), open).is_ok());
    assert!(refused.is_err());
}
