use std::collections::BTreeMap;

use lemonfiber_ports::service::{AnnounceTarget, Credential, Protocol};

use super::*;

fn given(protocol: &str, media: Option<&str>, credential: Credential) -> AnnounceTarget {
    AnnounceTarget {
        name: "dest".to_owned(),
        protocol: Protocol(protocol.to_owned()),
        host: "host".to_owned(),
        port: 9_000,
        credential,
        media_type: media.map(str::to_owned),
    }
}

fn account() -> Credential {
    Credential::UserPass {
        username: "fake".to_owned(),
        password: "fake-password".to_owned(),
    }
}

fn key() -> Credential {
    Credential::ApiKey("fake-key".to_owned())
}

#[test]
fn each_client_and_curator_is_written_as_autobrrs_own_kind() {
    let kind = |target: &AnnounceTarget| {
        downloader(target).map(|written| (written.kind, written.host, written.port))
    };
    assert_eq!(
        kind(&given("qbittorrent", None, account())),
        Ok(("QBITTORRENT".to_owned(), "http://host".to_owned(), 9_000))
    );
    assert_eq!(
        kind(&given("transmission", None, account())),
        Ok(("TRANSMISSION".to_owned(), "http://host".to_owned(), 9_000))
    );
    assert_eq!(
        kind(&given("sabnzbd", None, key())),
        Ok(("SABNZBD".to_owned(), "http://host:9000".to_owned(), 0))
    );
    assert_eq!(
        kind(&given("nzbget", None, key())),
        Ok(("NZBGET".to_owned(), "http://host:9000".to_owned(), 0))
    );
    for (media, curator) in [
        ("movies", "RADARR"),
        ("tv", "SONARR"),
        ("music", "LIDARR"),
        ("books", "READARR"),
    ] {
        assert_eq!(
            kind(&given("servarr", Some(media), key())).map(|(kind, _, _)| kind),
            Ok(curator.to_owned())
        );
    }
    assert_eq!(
        downloader(&given("servarr", Some("tv"), key())).map(|written| written.settings.apikey),
        Ok("fake-key".to_owned())
    );
}

#[test]
fn what_autobrr_cannot_be_handed_is_refused_without_its_credential() {
    for target in [
        given("deluge", None, account()),
        given("servarr", None, key()),
        given("servarr", Some("comics"), key()),
        given("qbittorrent", None, key()),
        given("servarr", Some("tv"), account()),
    ] {
        let refused = downloader(&target);
        assert!(
            refused
                .as_ref()
                .is_err_and(|why| why.starts_with("dest ") && !why.contains("fake")),
            "{refused:?}"
        );
    }
}

#[test]
fn a_destination_changes_where_autobrr_holds_it_otherwise_or_its_digest_differs() {
    let written =
        downloader(&given("qbittorrent", None, account())).unwrap_or_else(|_| unreachable!());
    let mut held = written.clone();
    held.id = Some(4);
    held.password = "<redacted>".to_owned();
    let mut kept = BTreeMap::new();
    kept.insert("dest".to_owned(), String::new());
    let planned = |held: &[Downloader], kept: &BTreeMap<String, String>, key: &str| {
        plan(held, std::slice::from_ref(&written), kept, key).unwrap_or_default()
    };
    assert_eq!(planned(&[held.clone()], &kept, "k").replaced.len(), 1);
    kept.insert("dest".to_owned(), digest("k", &written));
    assert!(planned(&[held.clone()], &kept, "k").is_empty());
    assert_eq!(
        planned(&[held.clone()], &kept, "other key").replaced.len(),
        1
    );
    let mut moved = held.clone();
    moved.host = "http://elsewhere".to_owned();
    assert_eq!(
        planned(&[moved], &kept, "k").replaced,
        vec![(4, written.clone())]
    );
    let mut gone = held;
    gone.name = "no longer given".to_owned();
    kept.insert("no longer given".to_owned(), String::new());
    let removed = planned(&[gone], &kept, "k");
    assert_eq!((removed.added, removed.removed), (vec![written], vec![4]));
}

#[test]
fn a_download_client_the_operator_added_is_never_replaced_or_removed() {
    let written =
        downloader(&given("qbittorrent", None, account())).unwrap_or_else(|_| unreachable!());
    let mut operators = written.clone();
    operators.id = Some(9);
    let refused = plan(
        &[operators.clone()],
        std::slice::from_ref(&written),
        &BTreeMap::new(),
        "k",
    );
    assert!(refused.is_err_and(|why| why.contains("named dest that lemonfiber did not add")));
    operators.name = "operator's own".to_owned();
    let planned = plan(&[operators], &[], &BTreeMap::new(), "k");
    assert!(planned.is_ok_and(|planned| planned.is_empty()));
}

#[test]
fn a_stored_destination_carries_its_id_and_no_rules() {
    let written =
        downloader(&given("qbittorrent", None, account())).unwrap_or_else(|_| unreachable!());
    let stored = body(&written, Some(3));
    assert_eq!(stored["id"], 3);
    assert_eq!(stored["settings"]["rules"]["enabled"], false);
    assert!(body(&written, None).get("id").is_none());
}

#[test]
fn a_digest_is_hexadecimal_and_keyed() {
    assert_eq!(hex(&[0, 15, 255]), "000fff");
    assert_ne!(digest_of("a", &["x"]), digest_of("b", &["x"]));
    assert_ne!(digest_of("a", &["x", "y"]), digest_of("a", &["xy"]));
}
