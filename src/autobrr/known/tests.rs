use serde_json::json;

use super::*;
use crate::autobrr::testing::irc;

fn indexers() -> Vec<Indexer> {
    serde_json::from_value(json!([
        { "id": 1, "name": "IPTorrents", "identifier": "ipt", "enabled": true, "implementation": "irc", "irc": irc() },
        { "id": 2, "name": "A feed", "identifier": "feed", "enabled": true, "implementation": "torznab" },
        { "id": 3, "name": "Unknown", "identifier": "nothing", "enabled": true, "implementation": "irc" },
        { "id": 4, "name": "Not IRC", "identifier": "feed2", "enabled": true, "implementation": "torznab", "irc": irc() },
    ]))
    .unwrap_or_default()
}

fn network(server: &str) -> Network {
    serde_json::from_value(json!({ "id": 1, "name": "n", "enabled": true, "server": server, "port": 6697, "tls": true, "nick": "x" }))
        .unwrap_or_else(|_| unreachable!())
}

#[test]
fn only_irc_indexers_whose_definition_announces_are_trackers() {
    let trackers = trackers(&indexers());
    assert_eq!(trackers.len(), 1);
    assert_eq!(trackers[0].name, "IPTorrents");
    assert_eq!(
        trackers[0].channels[0].announcers,
        vec![
            "IPT".to_owned(),
            "IPT_Announce".to_owned(),
            "FunTimes".to_owned()
        ]
    );
}

#[test]
fn a_tracker_is_found_by_its_channel_and_named_by_name_or_identifier() {
    let trackers = trackers(&indexers());
    let at = network("IRC.IPTorrents.com");
    assert!(announcing(&trackers, &at, "#IPT.announce").is_some());
    assert!(announcing(&trackers, &at, "#chat").is_none());
    assert!(announcing(&trackers, &network("irc.elsewhere.net"), "#ipt.announce").is_none());
    assert!(trackers[0].named("iptorrents"));
    assert!(trackers[0].named("IPT"));
    assert!(!trackers[0].named("btn"));
    assert!(trackers[0].channel("#ipt.announce").is_some());
    assert!(trackers[0].channel("#other").is_none());
}
