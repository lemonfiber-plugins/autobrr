//! The instants autobrr writes, RFC 3339 in Go's layout, read as whole Unix seconds.

use std::time::{SystemTime, UNIX_EPOCH};

use lemonfiber_ports::Instant;

/// `written` as the instant it names, or none where it is Go's zero instant, no instant,
/// or one before the epoch.
#[must_use]
pub fn instant(written: &str) -> Option<Instant> {
    seconds(written)
        .and_then(|seconds| u64::try_from(seconds).ok())
        .map(Instant::from_seconds)
}

/// The year Go's zero instant falls in, which autobrr writes for an instant that never was.
const ZERO_YEAR: i64 = 1;

/// `written` as whole Unix seconds, or none where it is Go's zero instant or no instant.
#[must_use]
pub fn seconds(written: &str) -> Option<i64> {
    let (date, rest) = written.split_once('T')?;
    let mut day = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, of_month) = (day.next()?.ok()?, day.next()?.ok()?, day.next()?.ok()?);
    if year <= ZERO_YEAR {
        return None;
    }
    let offset_at = rest.find(['Z', 'z', '+', '-'])?;
    let (clock, zone) = rest.split_at(offset_at);
    let clock = clock.split('.').next()?;
    let mut parts = clock.splitn(3, ':').map(str::parse::<i64>);
    let (hour, minute, second) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    let offset = zone_seconds(zone)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&of_month) {
        return None;
    }
    let days = civil_days(year, month, of_month);
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset)
}

/// How far `zone`, `Z` or `±HH:MM`, lies east of UTC, in seconds.
#[must_use]
pub fn zone_seconds(zone: &str) -> Option<i64> {
    if zone.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let (sign, hours_minutes) = match zone.split_at_checked(1)? {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return None,
    };
    let (hours, minutes) = hours_minutes.split_once(':')?;
    Some(sign * (hours.parse::<i64>().ok()? * 3_600 + minutes.parse::<i64>().ok()? * 60))
}

/// The zone `written` names after its clock, as [`zone_seconds`] reads it.
#[must_use]
pub fn zone_of(written: &str) -> Option<i64> {
    let (_, rest) = written.split_once('T')?;
    let offset_at = rest.find(['Z', 'z', '+', '-'])?;
    zone_seconds(rest.get(offset_at..)?)
}

/// Days from 1970-01-01 to the civil date given, by Howard Hinnant's algorithm, a day
/// past the month's end running on into the next.
#[must_use]
pub fn civil_days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

/// The civil date of `days` from 1970-01-01, as year, month and day.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let of_cycle = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * of_cycle + of_cycle / 4 - of_cycle / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = of_cycle + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The first day of the month `days` from 1970-01-01 falls in, as days from 1970-01-01.
#[must_use]
pub fn month_start(days: i64) -> i64 {
    let (year, month, _) = civil_from_days(days);
    civil_days(year, month, 1)
}

/// Now, in whole Unix seconds.
#[must_use]
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests;
