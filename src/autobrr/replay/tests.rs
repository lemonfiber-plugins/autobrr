use super::*;

fn mirror(name: &str, enabled: bool, identifiers: &[&str]) -> Mirror {
    Mirror {
        name: name.to_owned(),
        enabled,
        identifiers: identifiers.iter().map(|one| (*one).to_owned()).collect(),
    }
}

const AGAINST: Against<'static> = Against {
    tracker: "IPTorrents",
    identifier: "ipt",
    filter: None,
};

fn rejected(filter: &str, why: &str) -> Seen {
    Seen::Rejected {
        filter: filter.to_owned(),
        why: why.to_owned(),
    }
}

#[test]
fn nothing_is_settled_while_a_filter_holding_the_line_has_said_nothing() {
    let filters = [
        mirror("films", true, &["ipt"]),
        mirror("shows", true, &["ipt"]),
    ];
    assert_eq!(
        decided(&filters, &[rejected("films", "no")], &[], AGAINST, false),
        None
    );
}

#[test]
fn a_call_back_settles_it_caught_by_that_filter() {
    let filters = [mirror("films", true, &["ipt"])];
    assert_eq!(
        decided(&filters, &[], &[0], AGAINST, false),
        Some(AnnounceDecision::Caught {
            filter: "films".to_owned()
        })
    );
}

#[test]
fn a_filter_asked_about_that_another_caught_first_is_said_so() {
    let filters = [
        mirror("films", true, &["ipt"]),
        mirror("shows", true, &["ipt"]),
    ];
    let asked = Against {
        filter: Some("shows"),
        ..AGAINST
    };
    assert_eq!(
        decided(&filters, &[], &[0], asked, false),
        Some(AnnounceDecision::Uncaught {
            filters: vec![AnnounceUncaught {
                filter: "shows".to_owned(),
                why: "films caught it first".to_owned()
            }],
        })
    );
    let asked = Against {
        filter: Some("films"),
        ..AGAINST
    };
    assert_eq!(
        decided(&filters, &[], &[0], asked, false),
        Some(AnnounceDecision::Caught {
            filter: "films".to_owned()
        })
    );
}

#[test]
fn a_filter_asked_about_that_refused_the_line_is_said_alone() {
    let filters = [
        mirror("films", true, &["ipt"]),
        mirror("shows", true, &["ipt"]),
    ];
    let asked = Against {
        filter: Some("shows"),
        ..AGAINST
    };
    assert_eq!(
        decided(
            &filters,
            &[rejected("films", "no"), rejected("shows", "not a show")],
            &[],
            asked,
            false
        ),
        Some(AnnounceDecision::Uncaught {
            filters: vec![AnnounceUncaught {
                filter: "shows".to_owned(),
                why: "not a show".to_owned()
            }],
        })
    );
}

#[test]
fn a_call_back_for_no_filter_held_settles_nothing() {
    let filters = [mirror("films", true, &["ipt"])];
    assert_eq!(decided(&filters, &[], &[7], AGAINST, false), None);
}

#[test]
fn a_disabled_indexer_is_said_of_every_filter_holding_it() {
    let filters = [mirror("films", true, &["IPT"])];
    assert_eq!(
        decided(&filters, &[Seen::Disabled], &[], AGAINST, false),
        Some(AnnounceDecision::Uncaught {
            filters: vec![AnnounceUncaught {
                filter: "films".to_owned(),
                why: "IPTorrents is disabled".to_owned()
            }],
        })
    );
}

#[test]
fn an_unparsed_line_settles_it_unparsed() {
    assert_eq!(
        decided(&[], &[Seen::Unparsed], &[], AGAINST, false),
        Some(AnnounceDecision::Unparsed)
    );
}
