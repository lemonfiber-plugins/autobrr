use serde_json::json;

use super::*;
use crate::autobrr::known::Announced;
use crate::autobrr::testing::{FILM, GARBLED};
use crate::autobrr::wire::{Line, Proven};

fn announced(pattern: &str) -> Announced {
    Announced {
        name: "#ipt.announce".to_owned(),
        announcers: vec!["IPT".to_owned()],
        lines: vec![Line {
            pattern: pattern.to_owned(),
            tests: vec![Proven {
                line: FILM.to_owned(),
            }],
        }],
    }
}

fn message(nick: &str, line: &str, at: &str) -> Message {
    serde_json::from_value(json!({ "nick": nick, "msg": line, "time": at }))
        .unwrap_or_else(|_| unreachable!())
}

#[test]
fn patterns_read_what_their_definition_proves_them_with() {
    let patterns = Patterns::of("IPTorrents", &announced(r"\[(.+)] (.*)"));
    assert!(patterns
        .as_ref()
        .is_ok_and(|patterns| patterns.read(FILM) && !patterns.read(GARBLED)));
}

#[test]
fn a_fraction_of_a_second_orders_lines_within_one() {
    assert_eq!(fraction("2026-12-13T20:31:08.76Z"), 760_000_000);
    assert_eq!(fraction("2026-12-13T20:31:08Z"), 0);
}

#[test]
fn the_line_a_release_was_announced_with_is_its_announcers_newest_naming_it() {
    let indexers: Vec<crate::autobrr::wire::Indexer> = serde_json::from_value(json!([
        { "id": 1, "name": "IPTorrents", "identifier": "ipt", "enabled": true, "implementation": "irc", "irc": crate::autobrr::testing::irc() }
    ]))
    .unwrap_or_default();
    let trackers = crate::autobrr::known::trackers(&indexers);
    let heard = vec![
        (
            "#ipt.announce".to_owned(),
            vec![
                message("IPT", "old The Movie 2010", "2026-12-13T20:00:00Z"),
                message("IPT", "new The Movie 2010", "2026-12-13T20:00:00.5Z"),
                message("someone", "The Movie 2010 newest", "2026-12-13T21:00:00Z"),
            ],
        ),
        (
            "#elsewhere".to_owned(),
            vec![message(
                "IPT",
                "The Movie 2010 elsewhere",
                "2026-12-13T22:00:00Z",
            )],
        ),
    ];
    let found = line_of(&trackers[0], &heard, "The Movie 2010");
    assert_eq!(
        found.map(|message| message.msg.as_str()),
        Some("new The Movie 2010")
    );
    assert!(line_of(&trackers[0], &heard, "Absent").is_none());
}
