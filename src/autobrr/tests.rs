use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    AnnounceChannel, AnnounceChannelState, AnnounceDecision, AnnounceDestinations, AnnounceReplay,
    AnnounceTarget, AnnounceUncaught, Announcing as _, Credential, CredentialTaken, Failure,
    GrabCap, Handed, HeldBecause, Protocol,
};
use serde_json::{json, Value};

use super::testing::{Rig, EPISODE, FILM, FILM_RELEASE, GARBLED, PASSKEY};
use super::{channel_in_path, level};

macro_rules! same {
    ($got:expr, $want:expr $(, $($said:tt)*)?) => {{
        let got: Result<_, Failure> = $got;
        let want: Result<_, Failure> = $want;
        let _alike = [&got, &want];
        assert_eq!(format!("{:?}", got), format!("{:?}", want) $(, $($said)*)?)
    }};
}

fn replayed(line: &str, filter: Option<&str>) -> AnnounceReplay {
    AnnounceReplay {
        line: line.to_owned(),
        tracker: "IPTorrents".to_owned(),
        filter: filter.map(str::to_owned),
    }
}

fn judging(rig: &Rig, judge: impl Fn(&str, &str) -> Result<(), String> + Send + Sync + 'static) {
    *rig.pair
        .decider
        .judge
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(std::sync::Arc::new(judge));
}

fn films_catch_films(rig: &Rig) {
    judging(rig, |line, filter| match filter {
        "films" if line.contains("Movies") => Ok(()),
        "films" => Err("[match categories] not matching".to_owned()),
        _ if line.contains("TV") => Ok(()),
        _ => Err("[match releases] not matching".to_owned()),
    });
}

fn asked_of(
    asked: &[(Method, String, Option<String>)],
    fragment: &str,
) -> Vec<(Method, String, Option<String>)> {
    asked
        .iter()
        .filter(|(_, path, _)| path.contains(fragment))
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_line_a_filter_matches_reaches_no_download_client() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    let decision = rig.autobrr.replay(&replayed(FILM, None)).await;
    same!(
        decision,
        Ok(AnnounceDecision::Caught {
            filter: "films".to_owned()
        })
    );
    let decider = rig.pair.decider.asked();
    assert!(
        asked_of(&decider, "/api/downloaders").is_empty(),
        "{decider:?}"
    );
    let held = rig.pair.decider.held();
    assert!(held.downloaders.is_empty());
    for filter in &held.filters {
        let actions = filter["actions"].as_array().cloned().unwrap_or_default();
        assert_eq!(actions.len(), 1, "{filter}");
        assert_eq!(actions[0]["type"], "WEBHOOK");
        assert!(actions[0]["webhook_host"].as_str().is_some_and(
            |hook| hook.starts_with("http://autobrr-adapter:8080/lemonfiber/autobrr/decided/")
        ));
        assert_eq!(filter["max_downloads"], 0);
        assert_eq!(filter["external"], json!([]));
        assert_eq!(filter["delay"], 0);
        assert_eq!(filter["smart_episode"], false);
    }
    drop(held);
    let live = rig.pair.live.asked();
    assert!(asked_of(&live, "announce/process").is_empty());
    assert!(asked_of(&live, "/api/downloaders")
        .iter()
        .all(|(method, _, _)| *method == Method::Get));
}

#[tokio::test]
async fn the_decider_holds_no_real_key_and_no_way_to_sign_in_to_a_network() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    assert!(rig.autobrr.replay(&replayed(FILM, None)).await.is_ok());
    let held = rig.pair.decider.held();
    let written =
        serde_json::to_string(&(held.indexers.clone(), held.networks.clone())).unwrap_or_default();
    assert!(!written.contains(PASSKEY));
    assert_eq!(held.indexers[0]["settings"]["passkey"], "decider");
    assert_eq!(held.networks[0]["enabled"], true);
    assert_eq!(held.networks[0]["server"], "irc.iptorrents.com");
    assert_eq!(held.networks[0]["nick"], "decider");
    assert_eq!(held.networks[0]["use_bouncer"], true);
    assert_eq!(held.networks[0]["bouncer_addr"], "127.0.0.1:9");
    assert!(!written.contains("operator_bot"));
    assert!(!written.contains(super::testing::NETWORK_PASS));
    assert!(!written.contains(super::testing::RSSKEY));
    assert_eq!(held.networks[0]["pass"], "");
    assert_eq!(held.networks[0]["auth"]["mechanism"], "NONE");
    assert_eq!(held.networks[0]["invite_command"], "");
}

#[tokio::test]
async fn the_decider_is_signed_in_to_with_an_account_of_its_own_kept_owner_only() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    assert!(rig.autobrr.replay(&replayed(FILM, None)).await.is_ok());
    let decider = rig.pair.decider.asked();
    let bodies: String = decider
        .iter()
        .filter_map(|(_, _, body)| body.clone())
        .collect();
    assert!(!bodies.contains(super::testing::PASSWORD));
    assert!(!bodies.contains(super::testing::USERNAME));
    let made = super::hex::hex(&[super::testing::DECIDER_BYTE; 32]);
    assert_eq!(
        rig.pair.decider.held().account,
        Some((super::api::MADE_USER.to_owned(), made.clone()))
    );
    let live: String = rig
        .pair
        .live
        .asked()
        .iter()
        .filter_map(|(_, _, body)| body.clone())
        .collect();
    assert!(!live.contains(&made));
    let kept = rig.configuration.join(super::DECIDER_ACCOUNT);
    let held_with = std::fs::metadata(&kept)
        .map(|meta| std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777);
    assert_eq!(held_with.ok(), Some(0o600));
    let again = super::testing::autobrr(
        &rig.pair,
        &rig.configuration,
        &rig.live_directory,
        &rig.decider_directory,
    );
    same!(
        again.replay(&replayed(FILM, None)).await,
        Ok(AnnounceDecision::Caught {
            filter: "films".to_owned()
        })
    );
    let onboarded = rig
        .pair
        .decider
        .asked()
        .iter()
        .filter(|(method, path, _)| *method == Method::Post && path == "/api/auth/onboard")
        .count();
    assert_eq!(onboarded, 1);
}

#[tokio::test]
async fn a_line_a_lower_filter_catches_is_caught_by_it_and_said_of_the_higher() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    same!(
        rig.autobrr.replay(&replayed(EPISODE, None)).await,
        Ok(AnnounceDecision::Caught {
            filter: "shows".to_owned()
        })
    );
    same!(
        rig.autobrr.replay(&replayed(EPISODE, Some("films"))).await,
        Ok(AnnounceDecision::Uncaught {
            filters: vec![AnnounceUncaught {
                filter: "films".to_owned(),
                why: "[match categories] not matching".to_owned(),
            }],
        })
    );
}

#[tokio::test]
async fn a_line_every_filter_refuses_is_caught_by_none_with_each_ones_reason() {
    let rig = Rig::new(&[]);
    judging(&rig, |_, filter| Err(format!("{filter} wants none")));
    same!(
        rig.autobrr.replay(&replayed(FILM, None)).await,
        Ok(AnnounceDecision::Uncaught {
            filters: vec![
                AnnounceUncaught {
                    filter: "films".to_owned(),
                    why: "films wants none".to_owned()
                },
                AnnounceUncaught {
                    filter: "shows".to_owned(),
                    why: "shows wants none".to_owned()
                },
            ],
        })
    );
}

#[tokio::test]
async fn a_line_no_pattern_reads_is_unparsed() {
    let rig = Rig::new(&[]);
    same!(
        rig.autobrr.replay(&replayed(GARBLED, None)).await,
        Ok(AnnounceDecision::Unparsed)
    );
}

#[tokio::test]
async fn a_line_on_a_tracker_autobrr_does_not_know_is_unparsed_and_nothing_is_mirrored() {
    let rig = Rig::new(&[]);
    let mut unknown = replayed(FILM, None);
    unknown.tracker = "no-such-tracker".to_owned();
    same!(
        rig.autobrr.replay(&unknown).await,
        Ok(AnnounceDecision::Unparsed)
    );
    assert!(rig.pair.decider.asked().is_empty());
}

#[tokio::test]
async fn a_line_of_more_lines_than_its_tracker_announces_with_is_unparsed() {
    let rig = Rig::new(&[]);
    let twice = replayed(&format!("{FILM}\n{FILM}"), None);
    same!(
        rig.autobrr.replay(&twice).await,
        Ok(AnnounceDecision::Unparsed)
    );
}

#[tokio::test]
async fn a_filter_autobrr_does_not_hold_is_refused_by_name() {
    let rig = Rig::new(&[]);
    let decided = rig.autobrr.replay(&replayed(FILM, Some("nothing"))).await;
    same!(
        decided,
        Err(Failure::Refused {
            service: "autobrr".to_owned(),
            detail: "autobrr holds no filter named nothing".to_owned()
        })
    );
}

#[tokio::test]
async fn a_replay_with_no_token_written_is_refused() {
    let rig = Rig::new(&[("decided_token", "")]);
    let decided = rig.autobrr.replay(&replayed(FILM, None)).await;
    assert!(
        matches!(decided, Err(Failure::Refused { service, .. }) if service == "autobrr-decider")
    );
}

#[tokio::test]
async fn the_decider_is_mirrored_once_while_the_operator_changes_nothing() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    assert!(rig.autobrr.replay(&replayed(FILM, None)).await.is_ok());
    assert!(rig.autobrr.replay(&replayed(EPISODE, None)).await.is_ok());
    let made = asked_of(&rig.pair.decider.asked(), "/api/filters")
        .into_iter()
        .filter(|(method, _, _)| *method == Method::Post)
        .count();
    assert_eq!(made, 2);
    rig.pair.live.held().filters[1]["priority"] = json!(50);
    same!(
        rig.autobrr.replay(&replayed(EPISODE, None)).await,
        Ok(AnnounceDecision::Caught {
            filter: "shows".to_owned()
        })
    );
    let made = asked_of(&rig.pair.decider.asked(), "/api/filters")
        .into_iter()
        .filter(|(method, _, _)| *method == Method::Post)
        .count();
    assert_eq!(made, 4);
}

#[tokio::test]
async fn a_line_no_filter_holds_is_caught_by_none_saying_why_of_each() {
    let rig = Rig::new(&[]);
    judging(&rig, |_, _| Ok(()));
    for filter in &mut rig.pair.live.held().filters {
        filter["enabled"] = json!(false);
    }
    rig.pair.live.held().filters[0]["enabled"] = json!(true);
    rig.pair.live.held().filters[0]["indexers"] = json!([]);
    let decided = rig.autobrr.replay(&replayed(FILM, None)).await;
    same!(
        decided,
        Ok(AnnounceDecision::Uncaught {
            filters: vec![
                AnnounceUncaught {
                    filter: "films".to_owned(),
                    why: "it is not held against IPTorrents".to_owned()
                },
                AnnounceUncaught {
                    filter: "shows".to_owned(),
                    why: "it is disabled".to_owned()
                },
            ],
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_line_no_filter_decides_within_the_bound_is_caught_by_none_saying_so() {
    let rig = Rig::new(&[]);
    rig.pair
        .decider
        .quiet
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let decided = rig.autobrr.replay(&replayed(FILM, None)).await;
    let why = "it did not call back within 10 seconds".to_owned();
    same!(
        decided,
        Ok(AnnounceDecision::Uncaught {
            filters: vec![
                AnnounceUncaught {
                    filter: "films".to_owned(),
                    why: why.clone()
                },
                AnnounceUncaught {
                    filter: "shows".to_owned(),
                    why
                },
            ],
        })
    );
}

#[tokio::test]
async fn channels_are_answered_by_network_name_and_tracker() {
    let rig = Rig::new(&[]);
    same!(
        rig.autobrr.channels().await,
        Ok(vec![AnnounceChannel {
            network: "IPTorrents".to_owned(),
            name: "#ipt.announce".to_owned(),
            tracker: "IPTorrents".to_owned(),
            state: AnnounceChannelState::Connected,
            last_line: Some(1_797_193_872),
        }])
    );
    rig.pair.live.held().networks[0]["connected"] = json!(false);
    rig.pair.live.held().networks[0]["channels"][0]["last_announce"] =
        json!("0001-01-01T00:00:00Z");
    let channels = rig.autobrr.channels().await.unwrap_or_default();
    assert_eq!(channels[0].state, AnnounceChannelState::Disconnected);
    assert_eq!(channels[0].last_line, None);
}

fn written(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = super::instant::civil_from_days(days);
    let into = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        into / 3_600,
        into / 60 % 60,
        into % 60
    )
}

fn released(id: i64, name: &str, filter: &str, filter_id: i64, status: &str, at: &str) -> Value {
    json!({
        "id": id, "name": name, "filter": filter, "filter_status": "FILTER_APPROVED",
        "indexer": { "name": "IPTorrents", "identifier": "ipt" }, "timestamp": at,
        "action_status": [{ "id": id, "status": status, "action": format!("to {filter}"), "action_id": filter_id,
                            "client": "", "filter": filter, "filter_id": filter_id,
                            "rejections": if status == "PUSH_ERROR" { json!(["qbit did not answer: Post \"http://qbittorrent:8080/api?apikey=fake-secret\": refused"]) } else { json!([]) },
                            "timestamp": at }]
    })
}

#[tokio::test]
async fn filters_answer_their_cap_grabs_and_last_match_from_the_release_log() {
    let rig = Rig::new(&[]);
    let now = super::instant::now();
    let this_hour = now - now.rem_euclid(3_600);
    rig.pair.live.held().releases = vec![
        released(
            3,
            "Some Show S01E01",
            "shows",
            2,
            "PUSH_ERROR",
            &written(now),
        ),
        released(
            2,
            FILM_RELEASE,
            "films",
            1,
            "PUSH_APPROVED",
            &written(this_hour),
        ),
        released(
            1,
            "An Older Film",
            "films",
            1,
            "PUSH_APPROVED",
            &written(this_hour - 7_200),
        ),
    ];
    let filters = rig.autobrr.filters().await.unwrap_or_default();
    assert_eq!(filters.len(), 2);
    assert_eq!(filters[0].name, "films");
    assert_eq!(filters[0].destination, "qbit");
    assert_eq!(
        filters[0].cap,
        Some(GrabCap {
            grabs: 1,
            window: 3_600
        })
    );
    assert_eq!(filters[0].grabs, 1);
    assert!(filters[0].capped);
    assert_eq!(filters[0].last_matched, Some(this_hour));
    assert_eq!(filters[1].cap, None);
    assert_eq!(filters[1].grabs, 0);
    assert!(!filters[1].capped);
    same!(rig.autobrr.reload().await, Ok(filters));
    let held = rig.autobrr.held().await.unwrap_or_default();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].filter, "shows");
    assert_eq!(
        held[0].because,
        HeldBecause::Unanswered {
            destination: "to shows".to_owned(),
            why: "qbit did not answer: Post \"http://qbittorrent:8080/…\": refused".to_owned(),
        }
    );
}

fn heard(nick: &str, line: &str, at: &str) -> Value {
    json!({ "network": 1, "channel": "#ipt.announce", "nick": nick, "msg": line, "time": at })
}

#[tokio::test]
async fn lines_no_pattern_reads_are_counted_once_each_from_announcers_alone() {
    let rig = Rig::new(&[]);
    rig.pair.live.held().history.insert(
        "ipt.announce".to_owned(),
        vec![
            heard("IPT", FILM, "2026-12-13T20:31:08.1Z"),
            heard("IPT", GARBLED, "2026-12-13T20:31:09.2Z"),
            heard("someone", GARBLED, "2026-12-13T20:31:10Z"),
        ],
    );
    same!(
        rig.autobrr.unparsed().await.map(|unparsed| unparsed.lines),
        Ok(1)
    );
    same!(
        rig.autobrr.unparsed().await.map(|unparsed| unparsed.lines),
        Ok(1)
    );
    if let Some(lines) = rig.pair.live.held().history.get_mut("ipt.announce") {
        lines.push(heard("IPT", GARBLED, "2026-12-13T20:31:11Z"));
    }
    same!(
        rig.autobrr.unparsed().await.map(|unparsed| unparsed.lines),
        Ok(2)
    );
    rig.pair.live.held().history.insert(
        "ipt.announce".to_owned(),
        vec![heard("IPT", GARBLED, "2026-12-13T20:00:00Z")],
    );
    same!(
        rig.autobrr.unparsed().await.map(|unparsed| unparsed.lines),
        Ok(1)
    );
}

#[tokio::test]
async fn a_pattern_the_adapter_cannot_read_is_refused_naming_its_tracker() {
    let rig = Rig::new(&[]);
    rig.pair.live.held().indexers[0]["irc"]["channels"][0]["parse"]["lines"][0]["pattern"] =
        json!(r"(?<=look)behind");
    same!(
        rig.autobrr.unparsed().await,
        Err(Failure::Refused {
            service: "autobrr".to_owned(),
            detail: "pattern 1 of IPTorrents's definition for #ipt.announce is not one the adapter reads".to_owned(),
        })
    );
}

#[tokio::test]
async fn a_pattern_reading_its_proving_lines_otherwise_is_refused_naming_its_tracker() {
    let rig = Rig::new(&[]);
    rig.pair.live.held().indexers[0]["irc"]["channels"][0]["parse"]["lines"][0]["pattern"] =
        json!("^only this$");
    let refused = rig.autobrr.unparsed().await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("does not read the lines it is proven with"))
    );
}

#[tokio::test]
async fn the_line_last_matched_is_kept_once_heard_and_answered_after_autobrr_forgets_it() {
    let rig = Rig::new(&[]);
    same!(rig.autobrr.last_matched().await, Ok(None));
    rig.pair.live.held().releases = vec![released(
        2,
        FILM_RELEASE,
        "films",
        1,
        "PUSH_APPROVED",
        "2026-12-13T20:31:09Z",
    )];
    rig.pair.live.held().history.insert(
        "ipt.announce".to_owned(),
        vec![heard("IPT", FILM, "2026-12-13T20:31:08Z")],
    );
    let matched = rig.autobrr.last_matched().await.ok().flatten();
    assert_eq!(
        matched.as_ref().map(|matched| matched.line.as_str()),
        Some(FILM)
    );
    assert_eq!(
        matched.as_ref().map(|matched| matched.filter.as_str()),
        Some("films")
    );
    assert_eq!(
        matched.as_ref().map(|matched| matched.at),
        Some(1_797_193_869)
    );
    assert_eq!(rig.autobrr.last_matched().await.ok().flatten(), matched);
    rig.pair.live.held().history.clear();
    assert_eq!(rig.autobrr.last_matched().await.ok().flatten(), matched);
    let kept = rig.configuration.join(super::kept::FILE);
    let held_with = std::fs::metadata(&kept)
        .map(|meta| std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777);
    assert_eq!(held_with.ok(), Some(0o600));
}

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
    let kept =
        std::fs::read_to_string(rig.configuration.join(super::kept::FILE)).unwrap_or_default();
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
    let restarted = super::testing::autobrr(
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

#[tokio::test]
async fn a_destination_named_as_one_the_operator_added_is_refused_and_theirs_kept() {
    let rig = Rig::new(&[]);
    let mut given = qbittorrent(false, a_password('k'));
    given.destinations[0].name = "qbit".to_owned();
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
async fn tracker_keys_are_written_into_the_indexer_and_never_said_back() {
    let rig = Rig::new(&[(
        "tracker_keys",
        "ipt.passkey=fake-new-passkey\nipt.irc.invite_command=fake-invite\n",
    )]);
    assert!(rig.autobrr.look().await.is_ok());
    assert_eq!(
        rig.pair.live.held().indexers[0]["settings"]["passkey"],
        "fake-new-passkey"
    );
    assert_eq!(
        rig.pair.live.held().networks[0]["invite_command"],
        "fake-invite"
    );
    assert_eq!(
        rig.pair.live.held().indexers[0]["settings"]["rsskey"],
        super::testing::RSSKEY
    );
    assert_eq!(
        rig.pair.live.held().networks[0]["pass"],
        super::testing::NETWORK_PASS
    );
    let puts = |rig: &Rig| {
        rig.pair
            .live
            .asked()
            .iter()
            .filter(|(method, _, _)| *method == Method::Put)
            .count()
    };
    let written = puts(&rig);
    assert!(rig.autobrr.look().await.is_ok());
    assert_eq!(puts(&rig), written);
}

#[tokio::test]
async fn a_malformed_tracker_key_is_refused_by_its_line_without_its_value() {
    let rig = Rig::new(&[(
        "tracker_keys",
        "ipt.passkey=fake-ok\nfake-secret-without-a-setting\n",
    )]);
    let refused = rig.autobrr.look().await;
    let Err(Failure::Refused { detail, .. }) = refused else {
        unreachable!("{refused:?}");
    };
    assert!(detail.contains("line 2"));
    assert!(!detail.contains("fake-secret"));
    assert!(!detail.contains("fake-ok"));
}

#[tokio::test]
async fn a_tracker_key_for_an_indexer_autobrr_does_not_hold_is_refused_by_its_identifier() {
    let rig = Rig::new(&[("tracker_keys", "btn.passkey=fake-secret")]);
    let refused = rig.autobrr.look().await;
    let Err(Failure::Refused { detail, .. }) = refused else {
        unreachable!("{refused:?}");
    };
    assert!(detail.contains("btn"));
    assert!(!detail.contains("fake-secret"));
}

#[tokio::test]
async fn a_look_holds_the_live_instance_at_info_whatever_its_configuration_said() {
    let rig = Rig::new(&[]);
    let config = rig.live_directory.join(level::CONFIG);
    assert!(std::fs::write(&config, "host = \"0.0.0.0\"\nlogLevel = \"DEBUG\"\n").is_ok());
    assert!(rig.autobrr.look().await.is_ok());
    assert_eq!(
        std::fs::read_to_string(&config).ok().as_deref(),
        Some("host = \"0.0.0.0\"\nlogLevel = \"INFO\"\n")
    );
    let mode = std::fs::metadata(&config)
        .map(|meta| std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
}

#[test]
fn a_channel_is_named_in_a_path_without_its_hash_and_escaped() {
    assert_eq!(channel_in_path("#ipt.announce"), "ipt.announce");
    assert_eq!(channel_in_path("#a b/c"), "a%20b%2Fc");
}

#[tokio::test]
async fn the_live_instance_answers_while_its_liveness_does() {
    let rig = Rig::new(&[]);
    assert!(rig.autobrr.answers().await);
}

#[tokio::test]
async fn grabs_are_counted_across_every_page_of_the_release_log_the_window_reaches() {
    let rig = Rig::new(&[]);
    let now = super::instant::now();
    let most = i64::try_from(super::released::PAGE).unwrap_or_default() + 100;
    rig.pair.live.held().releases = (1..=most)
        .rev()
        .map(|id| released(id, FILM_RELEASE, "films", 1, "PUSH_APPROVED", &written(now)))
        .collect();
    let filters = rig.autobrr.filters().await.unwrap_or_default();
    assert_eq!(i64::from(filters[0].grabs), most);
    let pages = rig
        .pair
        .live
        .asked()
        .iter()
        .filter(|(_, path, _)| path.starts_with("/api/release?"))
        .count();
    assert_eq!(pages, 2);
    assert!(rig.autobrr.last_matched().await.is_ok());
    let asked_since = rig
        .pair
        .live
        .asked()
        .iter()
        .filter(|(_, path, _)| path.starts_with("/api/release?"))
        .count();
    assert_eq!(asked_since, pages + 1);
}

#[tokio::test]
async fn no_line_is_last_matched_where_nothing_matched_its_tracker_is_unknown_or_its_line_is_gone()
{
    let rig = Rig::new(&[]);
    rig.pair.live.held().releases.clear();
    same!(rig.autobrr.last_matched().await, Ok(None));
    let mut unknown = released(
        3,
        FILM_RELEASE,
        "films",
        1,
        "PUSH_APPROVED",
        "2026-12-13T20:31:09Z",
    );
    unknown["indexer"] = json!({ "name": "Elsewhere", "identifier": "elsewhere" });
    rig.pair.live.held().releases = vec![unknown];
    rig.pair.live.held().history.insert(
        "ipt.announce".to_owned(),
        vec![heard("IPT", FILM, "2026-12-13T20:31:08Z")],
    );
    same!(rig.autobrr.last_matched().await, Ok(None));
    rig.pair.live.held().history.clear();
    rig.pair.live.held().releases = vec![released(
        1,
        "A Film No Channel Kept",
        "films",
        1,
        "PUSH_APPROVED",
        &written(super::instant::now()),
    )];
    same!(rig.autobrr.last_matched().await, Ok(None));
}

#[tokio::test]
async fn a_live_configuration_that_cannot_be_held_at_info_is_refused() {
    let rig = Rig::new(&[]);
    let elsewhere = rig.live_directory.join("elsewhere.toml");
    assert!(std::fs::write(&elsewhere, "logLevel = \"DEBUG\"\n").is_ok());
    let config = rig.live_directory.join(super::level::CONFIG);
    let _ = std::fs::remove_file(&config);
    assert!(std::os::unix::fs::symlink(&elsewhere, &config).is_ok());
    let refused = rig.autobrr.look().await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.contains("could not be held at INFO"))
    );
    assert_eq!(
        std::fs::read_to_string(&elsewhere).ok().as_deref(),
        Some("logLevel = \"DEBUG\"\n")
    );
}

#[tokio::test]
async fn a_tracker_the_decider_holds_no_network_for_is_refused() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    rig.pair.live.held().networks.clear();
    let refused = rig.autobrr.replay(&replayed(FILM, None)).await;
    same!(
        refused,
        Err(Failure::Refused {
            service: "autobrr-decider".to_owned(),
            detail: "the decider holds no network IPTorrents announces on".to_owned(),
        })
    );
}

#[tokio::test]
async fn a_decider_log_that_cannot_be_read_is_refused() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    let log = rig.decider_directory.join("log");
    let _ = std::fs::remove_dir_all(&log);
    assert!(std::fs::create_dir_all(log.join("autobrr.log")).is_ok());
    let refused = rig.autobrr.replay(&replayed(FILM, None)).await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.starts_with("its log could not be read"))
    );
}

#[tokio::test]
async fn a_decider_log_that_cannot_be_read_while_a_replay_waits_is_refused() {
    let rig = Rig::new(&[]);
    let file = rig.decider_directory.join("log").join("autobrr.log");
    judging(&rig, move |_, _| {
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::create_dir_all(&file);
        Err("unread".to_owned())
    });
    let refused = rig.autobrr.replay(&replayed(FILM, None)).await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.starts_with("its log could not be read"))
    );
}

#[tokio::test]
async fn what_is_kept_that_cannot_be_read_refuses_the_destinations_asked() {
    let rig = Rig::new(&[]);
    assert!(std::fs::create_dir(rig.configuration.join(super::kept::FILE)).is_ok());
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

#[tokio::test]
async fn a_filter_the_adapter_cannot_read_is_refused_by_name() {
    let rig = Rig::new(&[]);
    films_catch_films(&rig);
    rig.pair.live.held().filters[0]["priority"] = json!("first");
    let refused = rig.autobrr.replay(&replayed(FILM, None)).await;
    assert!(
        matches!(refused, Err(Failure::Refused { detail, .. }) if detail.starts_with("its filter films is not read"))
    );
}

async fn what_a_look_refuses(rig: &Rig) -> String {
    match rig.autobrr.look().await {
        Err(Failure::Refused { detail, .. }) => detail,
        other => format!("{other:?}"),
    }
}

#[tokio::test]
async fn a_tracker_key_for_a_setting_or_network_autobrr_does_not_hold_is_refused_by_name() {
    let undeclared = Rig::new(&[("tracker_keys", "ipt.cookie=fake-secret")]);
    assert_eq!(
        what_a_look_refuses(&undeclared).await,
        "the tracker keys name ipt.cookie, and its definition declares no setting cookie"
    );
    let unnetworked = Rig::new(&[("tracker_keys", "ipt.irc.nick=fake-secret")]);
    unnetworked.pair.live.held().networks.clear();
    assert_eq!(
        what_a_look_refuses(&unnetworked).await,
        "the tracker keys name ipt.irc.nick, and autobrr holds no IRC network for ipt"
    );
}
