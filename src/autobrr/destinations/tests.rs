use std::collections::{BTreeMap, BTreeSet};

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
        plan(
            held,
            std::slice::from_ref(&written),
            (kept, &BTreeSet::new()),
            key,
        )
        .unwrap_or_default()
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

/// What handing `written` over autobrr's `held` takes, nothing kept.
fn unknown(held: &[Downloader], written: &[Downloader]) -> Result<Plan, String> {
    plan(held, written, (&BTreeMap::new(), &BTreeSet::new()), "k")
}

/// A destination, and a client of its name autobrr held already that is the same.
fn the_same() -> (Downloader, Downloader) {
    let written =
        downloader(&given("qbittorrent", None, account())).unwrap_or_else(|_| unreachable!());
    let mut operators = written.clone();
    operators.id = Some(9);
    operators.password = "<redacted>".to_owned();
    (written, operators)
}

#[test]
fn a_client_autobrr_held_already_is_taken_over_only_where_all_four_are_the_ones_handed() {
    let (written, operators) = the_same();
    let taken = unknown(
        std::slice::from_ref(&operators),
        std::slice::from_ref(&written),
    );
    assert_eq!(
        taken,
        Ok(Plan {
            taken: vec![(9, written.clone())],
            ..Plan::default()
        })
    );

    let differing: [fn(&mut Downloader); 5] = [
        |one| one.kind = "TRANSMISSION".to_owned(),
        |one| one.host = "http://elsewhere".to_owned(),
        |one| one.tls = true,
        |one| one.port += 1,
        |one| one.username = "somebody".to_owned(),
    ];
    for (n, change) in differing.into_iter().enumerate() {
        let mut other = operators.clone();
        change(&mut other);
        let refused = unknown(&[other], std::slice::from_ref(&written));
        assert!(
            refused.is_err_and(|why| why.contains("named dest that lemonfiber did not add")),
            "case {n}"
        );
    }
}

#[test]
fn a_client_that_is_the_same_and_switched_off_is_refused_with_the_two_ways_on() {
    let (written, mut operators) = the_same();
    operators.enabled = false;
    let why = unknown(&[operators], &[written]).err().unwrap_or_default();
    for said in [
        "the download client dest",
        "is switched off",
        "switch it on, or rename it",
    ] {
        assert!(why.contains(said), "{said}: {why}");
    }
}

#[test]
fn two_clients_of_one_name_are_refused_and_every_name_refused_is_said() {
    let (written, operators) = the_same();
    let mut other = written.clone();
    other.name = "other".to_owned();
    let mut elsewhere = other.clone();
    elsewhere.host = "http://elsewhere".to_owned();
    let refused = unknown(
        &[operators.clone(), operators, elsewhere],
        &[written, other],
    );
    let why = refused.err().unwrap_or_default();
    assert!(
        why.contains("2 download clients named dest that lemonfiber did not add"),
        "{why}"
    );
    assert!(
        why.contains("a download client named other that lemonfiber did not add"),
        "{why}"
    );
}

#[test]
fn a_client_taken_over_is_left_where_it_is_let_go_of_and_one_never_handed_is_not_touched() {
    let (_, operators) = the_same();
    let kept = BTreeMap::from([("dest".to_owned(), String::new())]);
    let taken = BTreeSet::from(["dest".to_owned()]);
    assert_eq!(
        plan(std::slice::from_ref(&operators), &[], (&kept, &taken), "k"),
        Ok(Plan {
            left: BTreeSet::from(["dest".to_owned()]),
            ..Plan::default()
        })
    );
    assert_eq!(
        plan(
            &[operators.clone(), operators.clone()],
            &[],
            (&kept, &BTreeSet::new()),
            "k"
        ),
        Ok(Plan {
            left: BTreeSet::from(["dest".to_owned()]),
            ..Plan::default()
        }),
        "which of two of one name is lemonfiber's is not known, so neither goes"
    );
    assert_eq!(unknown(&[operators], &[]), Ok(Plan::default()));
}

#[test]
fn a_client_taken_over_keeps_everything_that_was_not_handed() {
    let (written, _) = the_same();
    let held = serde_json::json!({
        "id": 9, "name": "dest", "type": "QBITTORRENT", "enabled": true,
        "host": written.host, "port": written.port, "tls": false, "tls_skip_verify": true,
        "username": written.username, "password": "<redacted>",
        "settings": { "rules": { "enabled": true, "max_active_downloads": 3 },
                      "auth": { "enabled": true, "password": "<redacted>" } }
    });
    let over = written_over(&held, &written);
    assert_eq!(over["password"], serde_json::json!(written.password));
    assert_eq!(over["id"], 9);
    assert_eq!(over["tls_skip_verify"], true);
    assert_eq!(over["settings"], held["settings"]);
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
fn a_digest_is_keyed_and_keeps_its_parts_apart() {
    assert_ne!(digest_of("a", &["x"]), digest_of("b", &["x"]));
    assert_ne!(digest_of("a", &["x", "y"]), digest_of("a", &["xy"]));
}
