use serde_json::json;

use super::*;
use crate::autobrr::instant::civil_days;

fn capped(grabs: u32, unit: &str, kind: &str, period: u32) -> Filter {
    serde_json::from_value(json!({
        "id": 1,
        "name": "films",
        "enabled": true,
        "max_downloads": grabs,
        "max_downloads_unit": unit,
        "max_downloads_window_type": kind,
        "max_downloads_period": period,
    }))
    .unwrap_or_else(|_| unreachable!())
}

const DAY: i64 = 86_400;

fn at(year: i64, month: i64, day: i64, seconds: i64) -> i64 {
    civil_days(year, month, day) * DAY + seconds
}

#[test]
fn a_filter_holding_no_cap_has_no_window() {
    assert_eq!(of(&capped(0, "HOUR", "", 0), 0, 0), None);
    assert_eq!(of(&capped(3, "", "", 0), 0, 0), None);
    assert_eq!(cap(&capped(3, "", "", 0), None), None);
}

#[test]
fn a_fixed_window_starts_at_the_start_of_its_unit() {
    let now = at(2026, 12, 16, 13 * 3_600 + 25 * 60 + 7);
    let start = |unit| of(&capped(1, unit, "FIXED", 0), now, 0).and_then(|window| window.start);
    assert_eq!(start("MINUTE"), Some(now - 7));
    assert_eq!(start("HOUR"), Some(now - 25 * 60 - 7));
    assert_eq!(start("DAY"), Some(at(2026, 12, 16, 0)));
    assert_eq!(start("WEEK"), Some(at(2026, 12, 13, 0)));
    assert_eq!(start("MONTH"), Some(at(2026, 12, 1, 0)));
    assert_eq!(start("FORTNIGHT"), Some(at(2026, 12, 16, 0)));
}

#[test]
fn a_fixed_week_starts_on_the_sunday_before_and_a_sunday_on_the_one_before_it() {
    let sunday = at(2026, 12, 13, 3_600);
    let window = of(&capped(1, "WEEK", "", 0), sunday, 0);
    assert_eq!(
        window.and_then(|window| window.start),
        Some(at(2026, 12, 6, 0))
    );
    assert_eq!(window.map(|window| window.length), Some(604_800));
}

#[test]
fn a_fixed_month_is_as_long_as_the_month() {
    let in_february = at(2026, 2, 10, 0);
    let window = of(&capped(1, "MONTH", "FIXED", 0), in_february, 0);
    assert_eq!(window.map(|window| window.length), Some(28 * 86_400));
}

#[test]
fn a_fixed_window_starts_in_autobrrs_own_zone() {
    let now = at(2026, 12, 16, 23 * 3_600 + 30 * 60);
    let east = of(&capped(1, "DAY", "FIXED", 0), now, 3_600);
    assert_eq!(
        east.and_then(|window| window.start),
        Some(at(2026, 12, 17, 0) - 3_600)
    );
}

#[test]
fn a_rolling_window_reaches_back_its_periods() {
    let now = at(2026, 12, 16, 12 * 3_600);
    let rolling = |unit, period| of(&capped(2, unit, "ROLLING", period), now, 0);
    assert_eq!(
        rolling("MINUTE", 5).and_then(|window| window.start),
        Some(now - 300)
    );
    assert_eq!(rolling("HOUR", 2).map(|window| window.length), Some(7_200));
    assert_eq!(
        rolling("DAY", 3).and_then(|window| window.start),
        Some(now - 3 * DAY)
    );
    assert_eq!(
        rolling("WEEK", 1).map(|window| window.length),
        Some(604_800)
    );
    assert_eq!(rolling("HOUR", 0).map(|window| window.length), Some(3_600));
    assert_eq!(
        rolling("MONTH", 2).and_then(|window| window.start),
        Some(at(2026, 10, 16, 12 * 3_600))
    );
}

#[test]
fn a_rolling_month_back_from_a_long_month_runs_into_the_next() {
    let now = at(2026, 3, 31, 0);
    let window = of(&capped(1, "MONTH", "ROLLING", 1), now, 0);
    assert_eq!(
        window.and_then(|window| window.start),
        Some(at(2026, 3, 3, 0))
    );
}

#[test]
fn a_rolling_month_reaches_back_across_a_year() {
    let now = at(2026, 1, 15, 0);
    let window = of(&capped(1, "MONTH", "ROLLING", 2), now, 0);
    assert_eq!(
        window.and_then(|window| window.start),
        Some(at(2025, 11, 15, 0))
    );
}

#[test]
fn a_cap_over_every_grab_ever_has_no_start() {
    let window = of(&capped(1, "EVER", "", 0), 1_000, 0);
    assert_eq!(
        window,
        Some(Window {
            start: None,
            length: EVER
        })
    );
    assert_eq!(
        cap(&capped(1, "EVER", "", 0), window),
        Some(GrabCap {
            grabs: 1,
            window: EVER
        })
    );
}

#[test]
fn a_cap_is_its_grabs_per_its_windows_length() {
    let filter = capped(4, "HOUR", "FIXED", 0);
    let window = of(&filter, 7_200, 0);
    assert_eq!(
        cap(&filter, window),
        Some(GrabCap {
            grabs: 4,
            window: 3_600
        })
    );
}
