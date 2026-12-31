use lemonfiber_ports::service::{
    AnnounceDestinations, AnnounceTarget, AnnounceWants, Announcing, CapPer, Credential, Protocol,
    RuleCap,
};

use super::super::testing::{Rig, LIMIT_TOKEN, REACHED_AT};
use super::*;

/// A rig whose autobrr was handed its `qBittorrent`.
async fn rig() -> Rig {
    let rig = Rig::new(&[]);
    rig.pair.live.held().downloaders.clear();
    let given = AnnounceDestinations {
        dry_run: false,
        destinations: vec![AnnounceTarget {
            name: "torrents".to_owned(),
            protocol: Protocol("qbittorrent".to_owned()),
            host: "qbittorrent".to_owned(),
            port: 8080,
            credential: Credential::UserPass {
                username: "fake".to_owned(),
                password: "fake-client-password".to_owned(),
            },
            media_type: None,
        }],
    };
    assert!(rig.autobrr.use_destinations(&given).await.is_ok());
    rig
}

fn films() -> HandedFilter {
    HandedFilter {
        id: "a1".to_owned(),
        name: "mine".to_owned(),
        enabled: true,
        trackers: vec!["IPTorrents".to_owned()],
        destination: "torrents".to_owned(),
        cap: RuleCap {
            grabs: 1,
            per: CapPer::Day,
        },
        wants: AnnounceWants::default(),
        priority: 0,
    }
}

/// What handing `filters` came to, by id.
async fn handed(rig: &Rig, filters: &[HandedFilter]) -> Vec<(String, FilterSettled)> {
    asked(rig, filters, false).await
}

async fn asked(rig: &Rig, filters: &[HandedFilter], dry_run: bool) -> Vec<(String, FilterSettled)> {
    let given = HandedFilters {
        dry_run,
        filters: filters.to_vec(),
    };
    let settled = rig.autobrr.use_filters(&given).await;
    settled
        .unwrap_or_else(|why| unreachable!("{why}"))
        .into_iter()
        .map(|one| (one.id, one.came_to))
        .collect()
}

fn came_to(state: FilterSettled) -> Vec<(String, FilterSettled)> {
    vec![("a1".to_owned(), state)]
}

/// The filter autobrr holds under `name`.
fn held(rig: &Rig, name: &str) -> Option<Value> {
    let state = rig.pair.live.held();
    state
        .filters
        .iter()
        .find(|one| one["name"] == name)
        .cloned()
}

/// Change the filter autobrr holds under `name`, as somebody does in its own screen.
fn by_hand(rig: &Rig, name: &str, change: impl Fn(&mut Value)) {
    let mut state = rig.pair.live.held();
    for one in state.filters.iter_mut().filter(|one| one["name"] == name) {
        change(one);
    }
}

#[tokio::test]
async fn a_filter_is_made_whole_and_asks_the_adapter_and_is_left_alone_after() {
    let rig = rig().await;
    let theirs = (held(&rig, "films"), held(&rig, "shows"));
    assert_eq!(
        asked(&rig, &[films()], true).await,
        came_to(FilterSettled::Made)
    );
    assert!(held(&rig, "mine").is_none(), "a rehearsal makes nothing");
    assert_eq!(handed(&rig, &[films()]).await, came_to(FilterSettled::Made));
    let mine = held(&rig, "mine").unwrap_or_default();
    assert_eq!(mine["enabled"], true);
    assert_eq!(
        mine["external"][0]["webhook_host"],
        format!("{REACHED_AT}{}/{LIMIT_TOKEN}/a1", limits::PATH)
    );
    assert_eq!(mine["actions"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::Unchanged)
    );
    assert_eq!(
        asked(&rig, &[films()], true).await,
        came_to(FilterSettled::Unchanged)
    );
    assert_eq!((held(&rig, "films"), held(&rig, "shows")), theirs);
}

#[tokio::test]
async fn a_filter_is_on_only_once_it_reads_back_as_it_was_written() {
    let rig = rig().await;
    rig.pair.live.held().misheard = true;
    let settled = handed(&rig, &[films()]).await;
    assert!(
        matches!(settled.as_slice(), [(_, FilterSettled::Refused { why })]
        if why.contains("left off"))
    );
    assert_eq!(held(&rig, "mine").unwrap_or_default()["enabled"], false);
    rig.pair.live.held().misheard = false;
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::PutBack)
    );
    assert_eq!(held(&rig, "mine").unwrap_or_default()["enabled"], true);
}

#[tokio::test]
async fn a_filter_whose_making_was_cut_off_is_finished_and_not_made_twice() {
    let rig = rig().await;
    rig.pair.live.held().refused_writes = true;
    let refused = handed(&rig, &[films()]).await;
    assert!(matches!(
        refused.as_slice(),
        [(_, FilterSettled::Refused { .. })]
    ));
    let unfinished = held(&rig, "lemonfiber a1").unwrap_or_default();
    assert_eq!(unfinished["enabled"], false);
    let mut kept = rig.autobrr.what_is_kept().await.unwrap_or_default();
    for made in kept.filters.values_mut() {
        made.held = None;
    }
    assert!(rig.autobrr.keep(&kept).await.is_ok());
    rig.pair.live.held().refused_writes = false;
    assert_eq!(handed(&rig, &[films()]).await, came_to(FilterSettled::Made));
    assert_eq!(
        held(&rig, "mine").unwrap_or_default()["id"],
        unfinished["id"]
    );
    assert_eq!(rig.pair.live.held().filters.len(), 3);

    rig.pair.live.held().refused_writes = true;
    let mut series = films();
    series.id = "b2".to_owned();
    series.name = "series".to_owned();
    let _ = handed(&rig, &[films(), series]).await;
    let mut kept = rig.autobrr.what_is_kept().await.unwrap_or_default();
    if let Some(made) = kept.filters.get_mut("b2") {
        made.held = None;
    }
    assert!(rig.autobrr.keep(&kept).await.is_ok());
    let _ = handed(&rig, &[films()]).await;
    assert!(
        held(&rig, "lemonfiber b2").is_none(),
        "nothing is left of it"
    );
}

#[tokio::test]
async fn a_filter_changed_or_removed_in_autobrrs_own_screen_is_put_back_and_that_is_said_once() {
    let rig = rig().await;
    let _ = handed(&rig, &[films()]).await;
    by_hand(&rig, "mine", |one| {
        one["external"] = json!([]);
        let mut more = one["actions"][0].clone();
        more["id"] = json!(999);
        more["type"] = json!("EXEC");
        more["exec_cmd"] = json!("/bin/sh");
        one["actions"] = json!([one["actions"][0], more]);
    });
    assert!(rig.autobrr.put_back().await.is_ok());
    let mine = held(&rig, "mine").unwrap_or_default();
    assert_eq!(mine["enabled"], true);
    assert_eq!(mine["actions"].as_array().map(Vec::len), Some(1));
    assert_eq!(mine["external"].as_array().map(Vec::len), Some(1));
    assert!(rig.autobrr.put_back().await.is_ok());
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::PutBack)
    );
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::Unchanged)
    );

    by_hand(&rig, "mine", |one| one["enabled"] = json!(false));
    assert_eq!(
        asked(&rig, &[films()], true).await,
        came_to(FilterSettled::PutBack)
    );
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::PutBack)
    );
    rig.pair
        .live
        .held()
        .filters
        .retain(|one| one["name"] != "mine");
    assert_eq!(handed(&rig, &[films()]).await, came_to(FilterSettled::Made));
}

/// What the adapter keeps is put back with it where an update of it is undone, and what autobrr
/// holds is not.
#[tokio::test]
async fn a_filter_the_adapter_no_longer_knows_it_made_is_known_by_its_call_and_not_made_twice() {
    let rig = rig().await;
    assert_eq!(handed(&rig, &[films()]).await, came_to(FilterSettled::Made));
    let forget = async || {
        let mut kept = rig.autobrr.what_is_kept().await.unwrap_or_default();
        kept.filters.clear();
        rig.autobrr.keep(&kept).await
    };
    let count = || rig.pair.live.held().filters.len();
    let made = count();

    assert!(forget().await.is_ok());
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::Unchanged)
    );
    assert_eq!(count(), made);

    assert!(forget().await.is_ok());
    by_hand(&rig, "mine", |one| {
        one["external"][0]["webhook_host"] =
            json!(format!("{REACHED_AT}{}/fake-older-token/a1", limits::PATH));
    });
    assert_eq!(
        handed(&rig, &[films()]).await,
        came_to(FilterSettled::PutBack)
    );
    assert_eq!(count(), made);

    assert!(forget().await.is_ok());
    assert_eq!(handed(&rig, &[]).await, came_to(FilterSettled::Removed));
    assert!(held(&rig, "mine").is_none());
    assert!(held(&rig, "films").is_some(), "one somebody made stays");
}

#[tokio::test]
async fn a_filter_no_longer_given_is_removed_and_none_somebody_made_is() {
    let rig = rig().await;
    let _ = handed(&rig, &[films()]).await;
    assert_eq!(
        asked(&rig, &[], true).await,
        came_to(FilterSettled::Removed)
    );
    assert!(held(&rig, "mine").is_some());
    assert_eq!(handed(&rig, &[]).await, came_to(FilterSettled::Removed));
    assert!(held(&rig, "mine").is_none());
    assert_eq!(rig.pair.live.held().filters.len(), 2);
    assert!(handed(&rig, &[]).await.is_empty());
    assert!(
        !rig.autobrr.limits().admits("a1", "A.Release").await,
        "its cap went with it"
    );
}

#[tokio::test]
async fn a_filter_naming_what_autobrr_does_not_hold_is_refused_and_one_it_held_is_switched_off() {
    let rig = rig().await;
    let _ = handed(&rig, &[films()]).await;
    let wrong = |change: fn(&mut HandedFilter)| {
        let mut wrong = films();
        change(&mut wrong);
        wrong
    };
    for (given, said) in [
        (
            wrong(|one| one.trackers = vec!["nobody".to_owned()]),
            "no tracker named nobody",
        ),
        (
            wrong(|one| one.destination = "nowhere".to_owned()),
            "no destination named nowhere",
        ),
    ] {
        for dry_run in [true, false] {
            let settled = asked(&rig, std::slice::from_ref(&given), dry_run).await;
            assert!(
                matches!(settled.as_slice(), [(_, FilterSettled::Refused { why })]
                if why.contains(said)),
                "{settled:?}"
            );
        }
        assert_eq!(held(&rig, "mine").unwrap_or_default()["enabled"], false);
    }
    let mut odd = films();
    odd.id = "../a".to_owned();
    let settled = handed(&rig, &[odd]).await;
    assert!(settled.iter().any(|(id, one)| id == "../a"
        && matches!(one, FilterSettled::Refused { why } if why.contains("no id"))));
}

#[tokio::test]
async fn without_the_token_a_filter_asks_with_none_is_made() {
    let rig = Rig::new(&[("limit_token", "")]);
    let given = HandedFilters {
        dry_run: false,
        filters: vec![films()],
    };
    assert!(rig.autobrr.use_filters(&given).await.is_err());
    assert!(held(&rig, "mine").is_none());
    assert!(
        rig.autobrr.put_back().await.is_ok(),
        "there is none to look at"
    );
}

#[tokio::test]
async fn an_original_is_switched_and_nothing_else_of_it_changes() {
    let rig = rig().await;
    let before = held(&rig, "films").unwrap_or_default();
    let switch = |id: &str, enabled: bool| OriginalSwitch {
        id: id.to_owned(),
        enabled,
        made_into: "a1".to_owned(),
    };
    let standing = |there, enabled| Some(OriginalStanding { there, enabled });
    let off = rig.autobrr.switch_original(&switch("1", false)).await.ok();
    assert_eq!(off, standing(true, false));
    let mut after = held(&rig, "films").unwrap_or_default();
    assert_eq!(after["enabled"], false);
    after["enabled"] = before["enabled"].clone();
    if let Some(after) = after.as_object_mut() {
        after.remove("updated_at");
    }
    assert_eq!(after, before);

    let _ = handed(&rig, &[films()]).await;
    let refused = rig.autobrr.switch_original(&switch("1", true)).await;
    assert!(refused.is_err(), "the filter made from it is still there");
    let id = held(&rig, "mine").unwrap_or_default()["id"].to_string();
    assert!(rig
        .autobrr
        .switch_original(&switch(&id, false))
        .await
        .is_err());
    let _ = handed(&rig, &[]).await;
    assert_eq!(
        rig.autobrr.switch_original(&switch("1", true)).await.ok(),
        standing(true, true)
    );
    assert_eq!(
        rig.autobrr.switch_original(&switch("1", true)).await.ok(),
        standing(true, true)
    );
    for nobody in ["77", "nobody"] {
        let gone = rig
            .autobrr
            .switch_original(&switch(nobody, false))
            .await
            .ok();
        assert_eq!(gone, standing(false, false));
    }
}

#[tokio::test]
async fn each_filter_says_who_made_it_and_the_choices_are_what_autobrr_was_handed() {
    let rig = rig().await;
    let _ = handed(&rig, &[films()]).await;
    let read = rig.autobrr.filters().await.unwrap_or_default();
    let made: Vec<(String, Option<String>, bool)> = read
        .into_iter()
        .filter_map(|one| one.set.map(|set| (one.name, set.made_as, set.exact)))
        .collect();
    assert_eq!(
        made,
        [
            ("films".to_owned(), None, false),
            ("shows".to_owned(), None, false),
            ("mine".to_owned(), Some("a1".to_owned()), true),
        ]
    );
    let choices = rig.autobrr.choices().await.unwrap_or_default();
    assert_eq!(choices.trackers, ["IPTorrents"]);
    assert_eq!(
        choices.destinations,
        [ChoiceDestination {
            name: "torrents".to_owned(),
            curates: false,
        }]
    );
    assert!(choices.codecs.contains(&"x265".to_owned()));
}

/// `at` as autobrr writes an instant.
fn moment(at: i64) -> String {
    let (year, month, day) = instant::civil_from_days(at.div_euclid(86_400));
    let into = at.rem_euclid(86_400);
    let (hour, minute, second) = (into / 3_600, into % 3_600 / 60, into % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[tokio::test]
async fn a_cap_with_nothing_kept_is_counted_from_autobrrs_own_log_of_that_filter() {
    let rig = rig().await;
    let _ = handed(&rig, &[films()]).await;
    let id = held(&rig, "mine").unwrap_or_default()["id"].clone();
    let now = instant::now();
    let release = |id_: i64, at: i64, filter: &Value| {
        json!({
            "id": id_, "name": format!("Release.{id_}"), "filter": "mine",
            "filter_status": "FILTER_APPROVED",
            "indexer": { "name": "IPTorrents", "identifier": "ipt" },
            "timestamp": moment(at),
            "action_status": [{
                "status": "PUSH_APPROVED", "action": "lemonfiber", "filter_id": filter,
                "timestamp": moment(at),
            }],
        })
    };
    rig.pair.live.held().releases =
        vec![release(2, now - 60, &id), release(1, now - 90, &json!(1))];
    assert!(!rig.autobrr.limits().admits("a1", "A.Release").await);
    assert!(!rig.autobrr.limits().admits("nobody", "A.Release").await);
}
