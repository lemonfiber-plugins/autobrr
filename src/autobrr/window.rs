//! A filter's cap, and the window autobrr counts its grabs in, as autobrr v1.92.0 bounds
//! it: a fixed window from the start of the current minute, hour, day, week from the
//! Sunday before today, or month, in autobrr's own zone; a rolling one over the last
//! so many units; or every grab ever.

use lemonfiber_ports::service::GrabCap;

use super::instant;
use super::wire::Filter;

/// Seconds in a minute, an hour, a day and a week.
const MINUTE: i64 = 60;
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;
const WEEK: i64 = 7 * DAY;

/// The window's length a cap over every grab ever is answered with.
pub const EVER: u32 = u32::MAX;

/// The statuses of an action autobrr counts as a grab inside a window.
pub const COUNTED: [&str; 2] = ["PUSH_APPROVED", "PENDING"];

/// Where a filter's window starts and how long it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// When it starts, in whole Unix seconds; none where it counts every grab ever.
    pub start: Option<i64>,
    /// Its length, in seconds.
    pub length: u32,
}

/// The window `filter` counts its grabs in at `now`, autobrr's zone lying `zone` seconds
/// east of UTC; none where it holds no cap.
#[must_use]
pub fn of(filter: &Filter, now: i64, zone: i64) -> Option<Window> {
    if filter.max_downloads == 0 || filter.max_downloads_unit.is_empty() {
        return None;
    }
    let unit = filter.max_downloads_unit.as_str();
    if unit == "EVER" {
        return Some(Window {
            start: None,
            length: EVER,
        });
    }
    let rolling = filter.max_downloads_window_type == "ROLLING";
    let periods = if rolling {
        i64::from(filter.max_downloads_period.max(1))
    } else {
        1
    };
    let local = now + zone;
    let today = local.div_euclid(DAY);
    let (start_local, length) = match (unit, rolling) {
        ("MINUTE", false) => (local - local.rem_euclid(MINUTE), MINUTE),
        ("HOUR", false) => (local - local.rem_euclid(HOUR), HOUR),
        ("WEEK", false) => {
            let weekday = (today + 4).rem_euclid(7);
            let to_sunday = (7 - weekday).rem_euclid(7);
            ((today + to_sunday - 7) * DAY, WEEK)
        }
        ("MONTH", false) => {
            let start = instant::month_start(today);
            let next = instant::month_start(start + 31);
            (start * DAY, (next - start) * DAY)
        }
        ("MINUTE", true) => (local - periods * MINUTE, periods * MINUTE),
        ("HOUR", true) => (local - periods * HOUR, periods * HOUR),
        ("WEEK", true) => (local - periods * WEEK, periods * WEEK),
        ("MONTH", true) => {
            let back = months_back(local, periods);
            (back, local - back)
        }
        (_, true) => (local - periods * DAY, periods * DAY),
        (_, false) => (today * DAY, DAY),
    };
    Some(Window {
        start: Some(start_local - zone),
        length: u32::try_from(length).unwrap_or(EVER),
    })
}

/// The instant `periods` calendar months before `local`, a day past the month's end
/// running on into the next, as `SQLite`'s date arithmetic does.
fn months_back(local: i64, periods: i64) -> i64 {
    let days = local.div_euclid(DAY);
    let into_day = local.rem_euclid(DAY);
    let (year, month, day) = instant::civil_from_days(days);
    let months = year * 12 + (month - 1) - periods;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    instant::civil_days(year, month, day) * DAY + into_day
}

/// The cap `filter` holds, as the contract answers it.
#[must_use]
pub fn cap(filter: &Filter, window: Option<Window>) -> Option<GrabCap> {
    window.map(|window| GrabCap {
        grabs: filter.max_downloads,
        window: window.length,
    })
}

#[cfg(test)]
mod tests;
