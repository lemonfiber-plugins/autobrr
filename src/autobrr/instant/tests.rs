use super::*;

#[test]
fn an_instant_autobrr_writes_is_read_as_unix_seconds() {
    assert_eq!(seconds("2026-12-13T20:31:20Z"), Some(1_797_193_880));
    assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
}

#[test]
fn a_fraction_of_a_second_is_passed_over() {
    assert_eq!(
        seconds("2026-12-13T20:31:08.760191876Z"),
        Some(1_797_193_868)
    );
}

#[test]
fn an_offset_is_taken_away_to_reach_utc() {
    assert_eq!(seconds("2026-12-13T21:31:20+01:00"), Some(1_797_193_880));
    assert_eq!(seconds("2026-12-13T19:01:20-01:30"), Some(1_797_193_880));
}

#[test]
fn gos_zero_instant_is_no_instant() {
    assert_eq!(seconds("0001-01-01T00:00:00Z"), None);
}

#[test]
fn what_is_not_an_instant_is_none() {
    for written in [
        "",
        "yesterday",
        "2026-12-13",
        "2026-13-13T00:00:00Z",
        "2026-12-32T00:00:00Z",
        "2026-12-13T00:00Z",
        "2026-12-13T00:00:00",
        "2026-12-13T00:00:00+0100",
        "2026-12-13T00:00:00*01:00",
        "2026-xx-13T00:00:00Z",
    ] {
        assert_eq!(seconds(written), None, "{written}");
    }
}

#[test]
fn a_zone_is_read_east_of_utc() {
    assert_eq!(zone_seconds("Z"), Some(0));
    assert_eq!(zone_seconds("z"), Some(0));
    assert_eq!(zone_seconds("+02:30"), Some(9_000));
    assert_eq!(zone_seconds("-05:00"), Some(-18_000));
    assert_eq!(zone_seconds(""), None);
    assert_eq!(zone_seconds("02:00"), None);
    assert_eq!(zone_seconds("+0200"), None);
    assert_eq!(zone_seconds("+xx:00"), None);
    assert_eq!(zone_seconds("+02:yy"), None);
    assert_eq!(zone_of("2026-12-13T20:31:20+01:00"), Some(3_600));
    assert_eq!(zone_of("2026-12-13T20:31:20.5Z"), Some(0));
    assert_eq!(zone_of("2026-12-13"), None);
    assert_eq!(zone_of("2026-12-13T20:31:20"), None);
}

#[test]
fn civil_dates_and_days_invert_each_other() {
    for days in [-800_000, -1, 0, 1, 59, 60, 365, 11_016, 20_800, 2_932_896] {
        let (year, month, day) = civil_from_days(days);
        assert_eq!(civil_days(year, month, day), days, "{days}");
    }
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(11_016), (2000, 2, 29));
}

#[test]
fn a_day_past_the_months_end_runs_on_into_the_next() {
    assert_eq!(civil_days(2026, 2, 31), civil_days(2026, 3, 3));
}

#[test]
fn a_month_starts_on_its_first_day() {
    let mid_march = civil_days(2026, 3, 17);
    assert_eq!(month_start(mid_march), civil_days(2026, 3, 1));
    assert_eq!(month_start(civil_days(2026, 3, 1)), civil_days(2026, 3, 1));
}

#[test]
fn now_is_after_this_code_was_written() {
    assert!(now() > 1_797_000_000);
}
