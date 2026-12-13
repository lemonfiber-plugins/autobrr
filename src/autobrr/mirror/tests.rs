use serde_json::json;

use super::*;

#[test]
fn a_mirrored_filter_sends_every_list_and_calls_back_alone() {
    let whole = json!({ "id": 9, "name": "films", "resolutions": null, "codecs": ["x264"], "downloads": { "hour_count": 1 },
                        "notifications": [{ "id": 1 }], "external": [{ "name": "script" }], "max_downloads": 3 });
    let mirrored = mirrored_filter(
        &whole,
        4,
        vec![json!({ "id": 2 })],
        "http://adapter/hook",
        1,
    );
    assert_eq!(mirrored["id"], 4);
    assert_eq!(mirrored["resolutions"], json!([]));
    assert_eq!(mirrored["codecs"], json!(["x264"]));
    assert_eq!(mirrored["announce_types"], json!([]));
    assert!(mirrored.get("downloads").is_none());
    assert!(mirrored.get("notifications").is_none());
    assert_eq!(mirrored["external"], json!([]));
    assert_eq!(mirrored["max_downloads"], 0);
    assert_eq!(mirrored["indexers"], json!([{ "id": 2 }]));
    assert_eq!(
        mirrored["actions"],
        json!([hook_action("http://adapter/hook", 1)])
    );
    assert_eq!(
        mirrored["actions"][0]["webhook_host"],
        "http://adapter/hook/1"
    );
}

#[test]
fn a_digest_changes_with_what_is_mirrored_and_not_with_what_autobrr_counts() {
    let operator = |whole: serde_json::Value| Operator {
        indexers: Vec::new(),
        networks: Vec::new(),
        filters: vec![(
            serde_json::from_value(whole.clone()).unwrap_or_else(|_| unreachable!()),
            whole,
        )],
    };
    let at = |downloads: i64, priority: i64| {
        operator(
            json!({ "id": 1, "name": "f", "enabled": true, "priority": priority, "downloads": { "hour_count": downloads } }),
        )
    };
    assert_eq!(at(1, 5).digest("hook"), at(7, 5).digest("hook"));
    assert_ne!(at(1, 5).digest("hook"), at(1, 6).digest("hook"));
    assert_ne!(at(1, 5).digest("hook"), at(1, 5).digest("other hook"));
    assert_eq!(without(&json!("not an object"), &["x"]), json!({}));
}

#[test]
fn a_tracker_whose_server_the_decider_holds_no_network_for_has_none() {
    let indexers: Vec<Indexer> = serde_json::from_value(json!([
        { "id": 1, "name": "IPTorrents", "identifier": "ipt", "enabled": true, "implementation": "irc", "irc": crate::autobrr::testing::irc() }
    ]))
    .unwrap_or_default();
    let trackers = crate::autobrr::known::trackers(&indexers);
    let mirrored = Mirrored {
        from: String::new(),
        filters: Vec::new(),
        networks: vec![(3, "irc.elsewhere.net".to_owned())],
    };
    assert_eq!(network_of(&mirrored, &trackers[0]), None);
    let mirrored = Mirrored {
        networks: vec![(3, "IRC.iptorrents.com".to_owned())],
        ..mirrored
    };
    assert_eq!(network_of(&mirrored, &trackers[0]), Some(3));
}
