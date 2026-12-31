use lemonfiber_ports::service::{
    AnnounceDestinations, AnnounceTarget, Announcing as _, Credential, CredentialTaken, Failure,
    Handed, Protocol,
};

use crate::autobrr::testing::Rig;

/// A password made at run time, `d` up to `last`.
fn a_password(last: char) -> String {
    ('d'..=last).collect()
}

fn qbittorrent(dry_run: bool, password: String) -> AnnounceDestinations {
    AnnounceDestinations {
        dry_run,
        destinations: vec![AnnounceTarget {
            name: "qBittorrent".to_owned(),
            protocol: Protocol("qbittorrent".to_owned()),
            host: "qbittorrent".to_owned(),
            port: 8080,
            credential: Credential::UserPass {
                username: "fake".to_owned(),
                password,
            },
            media_type: None,
        }],
    }
}

#[tokio::test]
async fn destinations_handed_replace_lemonfibers_own_and_again_change_nothing() {
    let rig = Rig::new(&[]);
    same!(
        rig.autobrr
            .use_destinations(&qbittorrent(true, a_password('m')))
            .await,
        Ok::<_, Failure>(Handed::Changed)
    );
    assert_eq!(rig.pair.live.held().downloaders.len(), 1);
    same!(
        rig.autobrr
            .use_destinations(&qbittorrent(false, a_password('m')))
            .await,
        Ok::<_, Failure>(Handed::Changed)
    );
    let held = rig.pair.live.held().downloaders.clone();
    assert_eq!(held.len(), 2);
    assert_eq!(held[1]["name"], "qBittorrent");
    assert_eq!(held[1]["type"], "QBITTORRENT");
    assert_eq!(held[1]["host"], "http://qbittorrent");
    assert_eq!(held[1]["port"], 8080);
    same!(
        rig.autobrr
            .use_destinations(&qbittorrent(false, a_password('m')))
            .await,
        Ok::<_, Failure>(Handed::Unchanged)
    );
    same!(
        rig.autobrr
            .use_destinations(&qbittorrent(true, a_password('p')))
            .await,
        Ok::<_, Failure>(Handed::Changed)
    );
    assert_eq!(
        rig.pair.live.held().downloaders[1]["password"],
        a_password('m')
    );
    same!(
        rig.autobrr
            .use_destinations(&qbittorrent(false, a_password('p')))
            .await,
        Ok::<_, Failure>(Handed::Changed)
    );
    assert_eq!(
        rig.pair.live.held().downloaders[1]["password"],
        a_password('p')
    );
    let kept = std::fs::read_to_string(rig.configuration.join(crate::autobrr::kept::FILE))
        .unwrap_or_default();
    assert!(!kept.contains(&a_password('p')));
}

#[tokio::test]
async fn a_download_client_the_operator_added_survives_destinations_that_do_not_name_it() {
    let rig = Rig::new(&[]);
    assert!(rig
        .autobrr
        .use_destinations(&qbittorrent(false, a_password('k')))
        .await
        .is_ok());
    let none = AnnounceDestinations {
        dry_run: false,
        destinations: Vec::new(),
    };
    same!(
        rig.autobrr.use_destinations(&none).await,
        Ok::<_, Failure>(Handed::Changed)
    );
    let held = rig.pair.live.held().downloaders.clone();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0]["name"], "qbit");
    assert_eq!(held[0]["password"], "fake-qbit-password");
    let restarted = crate::autobrr::testing::autobrr(
        &rig.pair,
        &rig.configuration,
        &rig.live_directory,
        &rig.decider_directory,
    );
    assert!(restarted
        .use_destinations(&qbittorrent(false, a_password('k')))
        .await
        .is_ok());
    same!(
        restarted.use_destinations(&none).await,
        Ok::<_, Failure>(Handed::Changed)
    );
    assert_eq!(rig.pair.live.held().downloaders.len(), 1);
}

/// The client the operator added themselves, as lemonfiber would hand it.
fn operators_own(dry_run: bool, password: String) -> AnnounceDestinations {
    let mut given = qbittorrent(dry_run, password);
    given.destinations[0].name = "qbit".to_owned();
    given
}

#[tokio::test]
async fn a_client_the_operator_added_that_is_the_same_is_taken_over_and_stays_once_let_go_of() {
    let rig = Rig::new(&[]);
    rig.pair.live.held().downloaders[0]["tls_skip_verify"] = true.into();
    let client = || rig.pair.live.held().downloaders[0].clone();
    let before = client();
    let changed = || Ok::<_, Failure>(Handed::Changed);
    let unchanged = || Ok::<_, Failure>(Handed::Unchanged);

    let rehearsed = operators_own(true, a_password('k'));
    same!(rig.autobrr.use_destinations(&rehearsed).await, changed());
    assert_eq!(client(), before);
    let given = operators_own(false, a_password('k'));
    same!(rig.autobrr.use_destinations(&given).await, changed());
    assert_eq!(client()["password"], a_password('k'));
    assert_eq!(client()["tls_skip_verify"], true);
    assert_eq!(client()["id"], before["id"]);
    assert_eq!(rig.pair.live.held().downloaders.len(), 1);
    same!(rig.autobrr.use_destinations(&given).await, unchanged());

    let given = operators_own(false, a_password('p'));
    same!(rig.autobrr.use_destinations(&given).await, changed());
    assert_eq!(client()["password"], a_password('p'));
    assert_eq!(client()["tls_skip_verify"], true);

    let none = AnnounceDestinations {
        dry_run: false,
        destinations: Vec::new(),
    };
    same!(rig.autobrr.use_destinations(&none).await, changed());
    same!(rig.autobrr.use_destinations(&none).await, unchanged());
    assert_eq!(client()["name"], "qbit");
    let left = rig.autobrr.destinations().await.unwrap_or_default();
    assert!(matches!(left.as_slice(), [one] if one.name == "qbit" && one.left));

    same!(rig.autobrr.use_destinations(&given).await, changed());
    let again = rig.autobrr.destinations().await.unwrap_or_default();
    assert!(matches!(again.as_slice(), [one] if !one.left));
}

#[tokio::test]
async fn a_destination_named_as_one_the_operator_added_is_refused_and_theirs_kept() {
    let rig = Rig::new(&[]);
    let given = operators_own(false, a_password('k'));
    rig.pair.live.held().downloaders[0]["username"] = "somebody".into();
    let refused = rig.autobrr.use_destinations(&given).await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("qbit that lemonfiber did not add"))
    );
    assert_eq!(
        rig.pair.live.held().downloaders[0]["password"],
        "fake-qbit-password"
    );
}

#[tokio::test]
async fn a_destination_autobrr_cannot_deliver_to_is_refused_before_anything_is_written() {
    let rig = Rig::new(&[]);
    let mut given = qbittorrent(false, a_password('k'));
    given.destinations[0].protocol = Protocol("deluge".to_owned());
    let refused = rig.autobrr.use_destinations(&given).await;
    assert!(matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("deluge")));
    assert_eq!(rig.pair.live.held().downloaders[0]["name"], "qbit");
}

#[tokio::test]
async fn each_destination_handed_answers_whether_autobrr_signs_in_to_it() {
    let rig = Rig::new(&[]);
    assert!(rig
        .autobrr
        .use_destinations(&qbittorrent(false, a_password('k')))
        .await
        .is_ok());
    same!(
        rig.autobrr.destinations().await.map(|answered| answered
            .into_iter()
            .map(|one| one.credential)
            .collect::<Vec<_>>()),
        Ok(vec![CredentialTaken::Accepted])
    );
    rig.pair.live.held().refused_tests.insert(
        "qBittorrent".to_owned(),
        "login failed: http://qbittorrent:8080/?token=fake-secret forbidden".to_owned(),
    );
    let answered = rig.autobrr.destinations().await.unwrap_or_default();
    assert_eq!(answered[0].name, "qBittorrent");
    assert_eq!(
        answered[0].credential,
        CredentialTaken::Refused {
            why: "login failed: http://qbittorrent:8080/… forbidden".to_owned()
        }
    );
}

#[tokio::test]
async fn what_is_kept_that_cannot_be_read_refuses_the_destinations_asked() {
    let rig = Rig::new(&[]);
    assert!(std::fs::create_dir(rig.configuration.join(crate::autobrr::kept::FILE)).is_ok());
    let refused = rig.autobrr.destinations().await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.starts_with("what the adapter keeps could not be kept"))
    );
}

#[tokio::test]
async fn what_cannot_be_kept_refuses_the_destinations_handed() {
    use std::os::unix::fs::PermissionsExt as _;
    let rig = Rig::new(&[]);
    let shut = std::fs::Permissions::from_mode(0o500);
    assert!(std::fs::set_permissions(&rig.configuration, shut).is_ok());
    let refused = rig
        .autobrr
        .use_destinations(&qbittorrent(false, a_password('k')))
        .await;
    let open = std::fs::Permissions::from_mode(0o700);
    assert!(std::fs::set_permissions(&rig.configuration, open).is_ok());
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.starts_with("what the adapter keeps could not be kept"))
    );
}

#[tokio::test]
async fn a_sign_in_autobrr_refuses_without_saying_why_is_said_by_its_status() {
    let rig = Rig::new(&[]);
    assert!(rig
        .autobrr
        .use_destinations(&qbittorrent(false, a_password('k')))
        .await
        .is_ok());
    rig.pair
        .live
        .held()
        .refused_tests
        .insert("qBittorrent".to_owned(), String::new());
    let answered = rig.autobrr.destinations().await.unwrap_or_default();
    assert_eq!(
        answered[0].credential,
        CredentialTaken::Refused {
            why: "autobrr answered 500".to_owned()
        }
    );
}
