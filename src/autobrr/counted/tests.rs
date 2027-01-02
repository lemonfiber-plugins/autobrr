use serde_json::json;

use super::*;

const CAP: Cap = Cap {
    grabs: 2,
    window: 3_600,
};
const NOW: i64 = 1_800_000_000;
const FILTER: i64 = 4;
const ANOTHER: i64 = 5;

fn said(id: i64, release: &str, at: i64, refused: bool) -> Logged {
    Logged {
        id,
        release: release.to_owned(),
        at,
        refused,
    }
}

fn release(id: i64, statuses: &[(&str, i64)]) -> Vec<Release> {
    let actions: Vec<_> = statuses
        .iter()
        .map(|(status, filter)| {
            json!({ "status": status, "action": "send", "filter_id": filter, "timestamp": "2027-01-15T08:00:00Z" })
        })
        .collect();
    serde_json::from_value(json!([{
        "id": id, "name": format!("Release {id}"), "filter": "films",
        "filter_status": "FILTER_APPROVED", "indexer": { "name": "T", "identifier": "t" },
        "timestamp": "2027-01-15T08:00:00Z", "action_status": actions,
    }]))
    .unwrap_or_default()
}

#[test]
fn a_cap_has_room_until_its_places_are_given_and_again_once_they_leave_the_window() {
    let mut counted = Counted::default();
    counted.give("one", NOW);
    assert!(counted.has_room(CAP));
    counted.give("two", NOW + 10);
    assert!(!counted.has_room(CAP));
    counted.expire(CAP, NOW + 3_599);
    assert_eq!(counted.taken(), 2);
    counted.expire(CAP, NOW + 3_600);
    assert_eq!(counted.taken(), 1);
}

#[test]
fn a_refusal_gives_back_one_place_of_its_release_and_only_once() {
    let mut counted = Counted::default();
    counted.give("one", NOW);
    counted.give("one", NOW);
    let refusal = [said(7, "one", NOW, true)];
    counted.take_back(&refusal);
    assert_eq!(counted.taken(), 1);
    counted.take_back(&refusal);
    assert_eq!(counted.taken(), 1);
}

#[test]
fn a_refusal_of_another_release_or_from_before_the_place_gives_none_back() {
    let mut counted = Counted::default();
    counted.give("one", NOW);
    counted.take_back(&[said(1, "two", NOW + 1, true), said(2, "one", NOW - 1, true)]);
    assert_eq!(counted.taken(), 1);
}

#[test]
fn a_place_is_not_given_back_for_anything_but_a_destinations_refusal() {
    for status in [
        "PUSH_APPROVED",
        "PUSH_ERROR",
        "PENDING",
        "A_STATUS_NOBODY_KNOWS",
    ] {
        let said = logged(&release(1, &[(status, FILTER)]), FILTER);
        assert_eq!(said.len(), 1, "{status}");
        let mut counted = Counted::default();
        counted.give("Release 1", 0);
        counted.take_back(&said);
        assert_eq!(counted.taken(), 1, "{status}");
    }
    let mut counted = Counted::default();
    counted.give("Release 1", 0);
    counted.take_back(&logged(&release(1, &[(REFUSED, FILTER)]), FILTER));
    assert_eq!(counted.taken(), 0);
}

#[test]
fn a_release_is_refused_only_where_every_action_of_the_filter_was() {
    let read: Vec<Release> = [
        release(1, &[(REFUSED, FILTER)]),
        release(2, &[(REFUSED, FILTER), ("PUSH_ERROR", FILTER)]),
        release(3, &[(REFUSED, FILTER), ("PUSH_APPROVED", ANOTHER)]),
        release(4, &[(REFUSED, ANOTHER)]),
    ]
    .concat();
    let refused: Vec<(i64, bool)> = logged(&read, FILTER)
        .into_iter()
        .map(|one| (one.id, one.refused))
        .collect();
    assert_eq!(refused, vec![(1, true), (2, false), (3, true)]);
}

#[test]
fn counting_anew_takes_a_place_for_each_release_not_refused() {
    let said = [said(1, "one", NOW, false), said(2, "two", NOW, true)];
    let mut counted = Counted::anew(&said);
    assert_eq!(counted.taken(), 1);
    counted.give("two", NOW);
    counted.take_back(&said);
    assert_eq!(counted.taken(), 2);
}
