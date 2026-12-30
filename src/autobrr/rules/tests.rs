use super::*;

/// The filter `id` lemonfiber keeps, wanting one of everything there is a field for.
fn given() -> HandedFilter {
    let one = |value: &str| vec![value.to_owned()];
    HandedFilter {
        id: "a1".to_owned(),
        name: "films".to_owned(),
        enabled: true,
        trackers: one("IPTorrents"),
        destination: "qbit".to_owned(),
        cap: RuleCap {
            grabs: 3,
            per: CapPer::Week,
        },
        wants: AnnounceWants {
            words: vec!["remux".to_owned(), "*proper*".to_owned()],
            without: one("cam"),
            titles: one("The Movie"),
            years: vec![2010, 2011],
            resolutions: one("1080p"),
            sources: one("BluRay"),
            codecs: one("x265"),
            groups: one("GROUP"),
            without_groups: one("OTHER"),
            smallest: Some(1),
            largest: Some(7_630_000_000),
            categories: one("Movies/*"),
            freeleech: true,
        },
        priority: 4,
    }
}

fn whole(given: &HandedFilter) -> Map<String, Value> {
    let indexers = vec![json!({ "id": 1, "identifier": "ipt", "name": "IPTorrents" })];
    let action = json!({ "name": NAMED, "type": "QBITTORRENT", "enabled": true, "client_id": 1 });
    written(
        given,
        given.enabled,
        &indexers,
        &action,
        "http://adapter/ask/a1",
    )
}

fn named(identifier: &str) -> Option<String> {
    (identifier == "ipt").then(|| "IPTorrents".to_owned())
}

/// `whole` with `field` set to `value`.
fn with(whole: &Map<String, Value>, field: &str, value: Value) -> Map<String, Value> {
    let mut whole = whole.clone();
    whole.insert(field.to_owned(), value);
    whole
}

#[test]
fn a_filter_reads_back_from_autobrr_as_it_was_given() {
    let given = given();
    let mut held = whole(&given);
    held.insert("id".to_owned(), json!(7));
    let set = set(&held, None, &named);
    assert_eq!(set.wants, given.wants);
    assert_eq!((set.priority, set.trackers), (4, given.trackers));
    assert_eq!(set.id, "7");
    assert!(!set.exact);
    assert_eq!(counted(given.cap).window, 604_800);
}

#[test]
fn a_filter_lemonfiber_made_carries_one_delivery_and_one_call_and_nothing_else_that_runs_or_calls()
{
    let held = whole(&given());
    assert_eq!(entries(&held, "actions").len(), 1);
    let calls = entries(&held, "external");
    assert!(matches!(calls.as_slice(), [call]
        if call["type"] == "WEBHOOK"
            && call["webhook_host"] == "http://adapter/ask/a1"
            && call["webhook_data"] == RELEASE
            && call["on_error"] == "REJECT"
            && !call.contains_key("exec_cmd")));
    let set = set(&held, Some("a1".to_owned()), &named);
    assert!(set.exact && set.beyond == 0);
}

#[test]
fn a_filter_somebody_changed_is_not_as_it_was_written_whatever_they_changed() {
    let written = whole(&given());
    let mut held = with(&written, "id", json!(7));
    held.insert("updated_at".to_owned(), json!("2026-12-30T00:00:00Z"));
    held.insert("announce_types".to_owned(), Value::Null);
    held.remove("containers");
    assert!(as_written(&held, &written, &[]));
    let mut acted = held.clone();
    acted["actions"][0]["exec_cmd"] = json!("/bin/sh");
    let mut unasked = held.clone();
    unasked["external"] = json!([]);
    let mut elsewhere = held.clone();
    elsewhere["external"][0]["webhook_host"] = json!("http://elsewhere");
    let mut going_on = held.clone();
    going_on["external"][0]["on_error"] = json!("CONTINUE");
    for changed in [
        with(&held, "name", json!("mine")),
        with(&held, "max_downloads", json!(100)),
        with(&held, "use_regex", json!(true)),
        with(&held, "delay", json!(5)),
        with(&held, "enabled", json!(false)),
        with(&held, "indexers", json!([])),
        with(&held, "notifications", json!([{ "id": 1 }])),
        acted,
        unasked,
        elsewhere,
        going_on,
    ] {
        assert!(!as_written(&changed, &written, &[]), "{changed:?}");
    }
    let off = with(&held, "enabled", json!(false));
    assert!(as_written(&off, &written, &["enabled"]));
}

#[test]
fn each_setting_there_is_no_field_for_is_counted_and_never_said() {
    let held = |changes: &[(&str, Value)]| {
        let mut held = Map::new();
        for (name, value) in changes {
            held.insert((*name).to_owned(), value.clone());
        }
        set(&held, None, &named)
    };
    for (changes, beyond) in [
        (vec![("name", json!("films")), ("delay", json!(0))], 0),
        (vec![("use_regex", json!(true)), ("tags", json!("a"))], 2),
        (vec![("years", json!("2010-2012,2015"))], 1),
        (vec![("min_size", json!("about 5"))], 1),
        (
            vec![
                ("release_profile_duplicate_id", json!(3)),
                ("release_profile_duplicate", json!({ "id": 3 })),
            ],
            1,
        ),
        (vec![("external", json!([{ "exec_cmd": "never-said" }]))], 1),
        (vec![("notifications", json!([{}, {}]))], 2),
        (
            vec![(
                "actions",
                json!([{ "type": "QBITTORRENT", "category": "a", "paused": false }, {}]),
            )],
            2,
        ),
    ] {
        let set = held(&changes);
        assert_eq!(set.beyond, beyond, "{changes:?}");
        assert!(!format!("{set:?}").contains("never-said"));
    }
    assert_eq!(
        held(&[("indexers", json!([{ "identifier": "other" }]))]).trackers,
        ["other"]
    );
    assert_ne!(
        held(&[("delay", json!(1))]).revision,
        held(&[("delay", json!(2))]).revision
    );
    assert_eq!(
        held(&[("updated_at", json!("1"))]).revision,
        held(&[("updated_at", json!("2"))]).revision
    );
}

#[test]
fn a_size_is_read_in_the_units_autobrr_writes_and_no_other_is_guessed() {
    for (text, size) in [
        ("12 B", Some(12)),
        ("5GB", Some(5_000_000_000)),
        ("2 GiB", Some(2_147_483_648)),
        ("100", Some(100)),
        ("", None),
        ("1.5GB", None),
        ("5 parsecs", None),
        ("99999999999 TB", None),
    ] {
        assert_eq!(bytes(text), size, "{text}");
    }
}
