use serde_json::json;

use super::*;

fn releases(written: serde_json::Value) -> Vec<Release> {
    serde_json::from_value(written).unwrap_or_default()
}

fn filter(id: i64, name: &str) -> Filter {
    serde_json::from_value(json!({ "id": id, "name": name, "enabled": true }))
        .unwrap_or_else(|_| unreachable!())
}

#[test]
fn autobrrs_zone_is_read_from_its_newest_action_or_is_utc() {
    let held = releases(json!([
        { "id": 1, "name": "r", "filter": "f", "filter_status": "FILTER_APPROVED", "indexer": { "name": "i", "identifier": "i" },
          "timestamp": "2026-12-13T20:00:00Z", "action_status": [{ "status": "PUSH_APPROVED", "action": "a", "timestamp": "2026-12-13T21:00:00+01:00" }] }
    ]));
    assert_eq!(zone(&held), 3_600);
    assert_eq!(zone(&[]), 0);
}

#[test]
fn a_grab_is_counted_once_a_release_however_many_actions_pushed_it() {
    let held = releases(json!([
        { "id": 1, "name": "r", "filter": "f", "filter_status": "FILTER_APPROVED", "indexer": { "name": "i", "identifier": "i" },
          "timestamp": "2026-12-13T20:00:00Z", "action_status": [
            { "status": "PUSH_APPROVED", "action": "a", "filter_id": 1, "timestamp": "2026-12-13T20:00:00Z" },
            { "status": "PENDING", "action": "b", "filter_id": 1, "timestamp": "2026-12-13T20:00:00Z" },
            { "status": "PUSH_REJECTED", "action": "c", "filter_id": 1, "timestamp": "2026-12-13T20:00:00Z" },
            { "status": "PUSH_APPROVED", "action": "d", "filter_id": 2, "timestamp": "2026-12-13T20:00:00Z" }
        ] }
    ]));
    assert_eq!(grabs(&held, &filter(1, "f"), None), 1);
    let later = Window {
        start: Some(1_797_200_000),
        length: 3_600,
    };
    assert_eq!(grabs(&held, &filter(1, "f"), Some(later)), 0);
}

#[test]
fn a_filter_with_no_enabled_action_delivers_nowhere_named() {
    let quiet: Filter = serde_json::from_value(json!({ "id": 1, "name": "f", "enabled": true,
        "actions": [{ "name": "off", "type": "QBITTORRENT", "enabled": false, "client_id": 1 },
                    { "name": "a script", "type": "EXEC", "enabled": true, "client_id": 0 }] }))
    .unwrap_or_else(|_| unreachable!());
    assert_eq!(destination(&quiet, &[]), "a script");
    assert_eq!(destination(&filter(1, "f"), &[]), "");
}

#[test]
fn the_log_reaches_back_once_every_window_and_every_filters_last_match_is_read() {
    let held = releases(json!([
        { "id": 2, "name": "r", "filter": "f", "filter_status": "FILTER_APPROVED", "indexer": { "name": "i", "identifier": "i" }, "timestamp": "2026-12-13T20:00:00Z" },
        { "id": 1, "name": "q", "filter": "g", "filter_status": "FILTER_APPROVED", "indexer": { "name": "i", "identifier": "i" }, "timestamp": "2026-12-13T19:00:00Z" }
    ]));
    let filters = [filter(1, "f"), filter(2, "g")];
    let early = Some(Window {
        start: Some(1_797_100_000),
        length: 3_600,
    });
    let late = Some(Window {
        start: Some(1_797_200_000),
        length: 3_600,
    });
    assert!(reaches_back(&held, &filters, &[late]));
    assert!(!reaches_back(&held, &filters, &[early]));
    assert!(!reaches_back(&held, &[filter(3, "h")], &[]));
    assert!(!reaches_back(
        &held,
        &filters,
        &[Some(Window {
            start: None,
            length: u32::MAX
        })]
    ));
    assert!(!reaches_back(&[], &[], &[]));
}

#[test]
fn a_match_pushed_again_since_it_failed_is_no_longer_held() {
    let held = releases(json!([
        { "id": 1, "name": "r", "filter": "f", "filter_status": "FILTER_APPROVED", "indexer": { "name": "i", "identifier": "i" },
          "timestamp": "2026-12-13T20:00:00Z", "action_status": [
            { "status": "PUSH_APPROVED", "action": "a", "action_id": 7, "timestamp": "2026-12-13T20:05:00Z" },
            { "status": "PUSH_ERROR", "action": "a", "action_id": 7, "client": "qbit", "rejections": ["down"], "timestamp": "2026-12-13T20:00:00Z" },
            { "status": "PUSH_ERROR", "action": "b", "action_id": 8, "client": "qbit", "rejections": ["down"], "timestamp": "2026-12-13T20:00:00Z" },
            { "status": "PUSH_ERROR", "action": "c", "action_id": 9, "client": "qbit", "filter": "g", "rejections": ["full"], "timestamp": "2026-12-13T20:00:00Z" }
        ] }
    ]));
    assert_eq!(
        super::held(&held),
        vec![
            HeldMatch {
                filter: "f".to_owned(),
                release: "r".to_owned(),
                because: HeldBecause::Unanswered {
                    destination: "qbit".to_owned(),
                    why: "down".to_owned()
                },
            },
            HeldMatch {
                filter: "g".to_owned(),
                release: "r".to_owned(),
                because: HeldBecause::Unanswered {
                    destination: "qbit".to_owned(),
                    why: "full".to_owned()
                },
            }
        ]
    );
}
