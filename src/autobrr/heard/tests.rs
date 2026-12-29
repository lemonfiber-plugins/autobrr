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
fn a_definition_is_tested_with_the_first_line_each_pattern_is_proven_with() {
    let named = announced(r"\[.+] (?P<releaseName>.*?) - .*");
    let mut two = named.clone();
    two.lines.insert(
        0,
        Line {
            pattern: "New torrent".to_owned(),
            tests: vec![Proven {
                line: "New torrent".to_owned(),
            }],
        },
    );
    let wanted = "*The*Movie*".to_owned();

    assert_eq!(proven(&named), Some((vec![FILM], wanted.clone())));
    assert_eq!(proven(&two), Some((vec!["New torrent", FILM], wanted)));
}

#[test]
fn a_brace_that_begins_no_count_is_read_as_itself() {
    let read =
        |pattern: &str, line: &str| compiled(pattern).is_ok_and(|pattern| pattern.is_match(line));

    assert!(read(r"^{(.+)}\s::\s\d{2}$", "{tv} :: 20"));
    assert!(read(r"^{\p{Lu}\{a{1,}b{1,2}{x$", "{A{aabb{x"));
    assert!(compiled("(").is_err());
}

#[test]
fn a_definition_proven_with_no_line_or_naming_no_release_is_not_tested() {
    let mut unproven = announced(r"\[.+] (?P<releaseName>.*?) - .*");
    unproven.lines[0].tests.clear();

    assert_eq!(proven(&unproven), None);
    assert_eq!(proven(&announced(r"\[(.+)] (.*)")), None);
}
