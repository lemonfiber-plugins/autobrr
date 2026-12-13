use std::os::unix::fs::PermissionsExt as _;

use super::*;
use crate::autobrr::testing::Directory;

#[test]
fn a_level_other_than_info_is_written_info() {
    assert_eq!(
        held_at_info("host = \"0.0.0.0\"\nlogLevel = \"DEBUG\"\nport = 7474\n").as_deref(),
        Some("host = \"0.0.0.0\"\nlogLevel = \"INFO\"\nport = 7474\n")
    );
    assert_eq!(
        held_at_info("  logLevel=\"TRACE\"").as_deref(),
        Some("logLevel = \"INFO\"\n")
    );
}

#[test]
fn a_configuration_naming_no_level_is_given_info() {
    assert_eq!(
        held_at_info("host = \"0.0.0.0\"\n").as_deref(),
        Some("host = \"0.0.0.0\"\nlogLevel = \"INFO\"\n")
    );
    assert_eq!(held_at_info("").as_deref(), Some("logLevel = \"INFO\"\n"));
}

#[test]
fn a_configuration_at_info_is_left_alone_and_a_like_named_key_is_not_the_level() {
    assert_eq!(
        held_at_info("logLevel = \"INFO\"\nlogLevelOther = 1\n"),
        None
    );
    assert_eq!(
        held_at_info("logLevelOther = \"DEBUG\"\n").as_deref(),
        Some("logLevelOther = \"DEBUG\"\nlogLevel = \"INFO\"\n")
    );
}

#[tokio::test]
async fn a_reload_of_what_is_written_never_finds_the_live_instance_at_debug() {
    let directory = Directory::new();
    let shared = Shared::at(directory.path());
    let config = directory.path().join(CONFIG);
    for written in [
        "logLevel = \"DEBUG\"\n",
        "logLevel = \"TRACE\"\n",
        "host = \"0.0.0.0\"\n",
    ] {
        assert!(std::fs::write(&config, written).is_ok());
        assert_eq!(hold(&shared).await, Ok(true));
        let read: toml::Table = std::fs::read_to_string(&config)
            .unwrap_or_default()
            .parse()
            .unwrap_or_default();
        assert_eq!(
            read.get("logLevel").and_then(toml::Value::as_str),
            Some(LEVEL)
        );
    }
    assert_eq!(hold(&shared).await, Ok(false));
}

#[tokio::test]
async fn the_configuration_is_written_for_its_owner_alone_however_it_was_held() {
    let directory = Directory::new();
    let shared = Shared::at(directory.path());
    let config = directory.path().join(CONFIG);
    for mode in [0o644, 0o640, 0o600] {
        assert!(std::fs::write(&config, "logLevel = \"DEBUG\"\n").is_ok());
        assert!(std::fs::set_permissions(&config, std::fs::Permissions::from_mode(mode)).is_ok());
        assert_eq!(hold(&shared).await, Ok(true));
        let written = std::fs::metadata(&config).map(|meta| meta.permissions().mode() & 0o777);
        assert_eq!(written.ok(), Some(0o600), "{mode:o}");
    }
}
