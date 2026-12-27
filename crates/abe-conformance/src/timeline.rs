//! Trace timeline utilities: RFC 3339 timestamp parsing and temporal ordering.
//!
//! Conformance needs to determine "whether events are out of order" and "clock skew between evidence and events",
//! which requires parsing `observed_at` into a comparable point in time. This module implements only the minimal subset needed
//! (UTC `Z` or `±hh:mm` offset, optional fractional seconds), without introducing extra dependencies
//! (ABE-ENG-001 §6: minimal dependency surface, reproducible).
//!
//! Unparseable timestamps return `None`. Callers must use this to issue a "cannot establish temporal order" diagnostic,
//! and **must not** treat unparseable as "time consistent" (fail-closed).

/// Parse an RFC 3339 timestamp into Unix seconds.
///
/// Supports `YYYY-MM-DDThh:mm:ss[.frac](Z|z|±hh:mm)`; fractional seconds are ignored (second-level precision is sufficient
/// for determining out-of-order events and clock skew). Leap seconds (`ss = 60`) are not supported; returns `None` and leaves diagnosis to the caller.
pub fn parse_rfc3339_utc(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() < 20 {
        return None;
    }

    let year = parse_digits(bytes, 0, 4)?;
    expect_byte(bytes, 4, b'-')?;
    let month = parse_digits(bytes, 5, 2)?;
    expect_byte(bytes, 7, b'-')?;
    let day = parse_digits(bytes, 8, 2)?;
    match bytes[10] {
        b'T' | b't' => {}
        _ => return None,
    }
    let hour = parse_digits(bytes, 11, 2)?;
    expect_byte(bytes, 13, b':')?;
    let minute = parse_digits(bytes, 14, 2)?;
    expect_byte(bytes, 16, b':')?;
    let second = parse_digits(bytes, 17, 2)?;

    let mut index = 19;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return None;
        }
    }

    let offset_seconds = match bytes.get(index) {
        Some(b'Z') | Some(b'z') => {
            index += 1;
            0
        }
        Some(b'+') | Some(b'-') => {
            let sign = if bytes[index] == b'-' { -1 } else { 1 };
            let offset_hour = parse_digits(bytes, index + 1, 2)?;
            expect_byte(bytes, index + 3, b':')?;
            let offset_minute = parse_digits(bytes, index + 4, 2)?;
            if offset_hour > 23 || offset_minute > 59 {
                return None;
            }
            index += 6;
            sign * (i64::from(offset_hour) * 3600 + i64::from(offset_minute) * 60)
        }
        _ => return None,
    };

    if index != bytes.len() {
        return None;
    }
    if !(1..=12).contains(&month) {
        return None;
    }
    if day == 0 || day > days_in_month(year, month) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let days = days_from_civil(i64::from(year), month, day);
    Some(
        days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)
            - offset_seconds,
    )
}

/// Format Unix seconds as RFC 3339 UTC (`YYYY-MM-DDThh:mm:ssZ`).
///
/// Inverse of [`parse_rfc3339_utc`] (at second-level precision), used to stamp collection times.
pub fn format_rfc3339_utc(unix_seconds: i64) -> String {
    let days = unix_seconds.div_euclid(86_400);
    let seconds_of_day = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Error returned when the system clock is unavailable (predates the Unix epoch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockUnavailable;

/// Current system time (UTC, second precision, RFC 3339).
///
/// Returns `Err(ClockUnavailable)` if the system clock predates the Unix epoch,
/// rather than fabricating the epoch as a real timestamp. Callers must not
/// treat the Unix epoch as a valid collection time.
pub fn now_rfc3339() -> Result<String, ClockUnavailable> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .map_err(|_| ClockUnavailable)?;
    Ok(format_rfc3339_utc(seconds))
}

/// Absolute skew between two timestamps (in seconds).
pub fn absolute_skew_seconds(left: &str, right: &str) -> Option<u64> {
    let left = parse_rfc3339_utc(left)?;
    let right = parse_rfc3339_utc(right)?;
    Some((left - right).unsigned_abs())
}

fn parse_digits(bytes: &[u8], start: usize, len: usize) -> Option<u32> {
    let slice = bytes.get(start..start + len)?;
    let mut value = 0u32;
    for byte in slice {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

fn expect_byte(bytes: &[u8], index: usize, expected: u8) -> Option<()> {
    if bytes.get(index) == Some(&expected) {
        Some(())
    } else {
        None
    }
}

fn is_leap_year(year: u32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Gregorian date → days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Days since 1970-01-01 → Gregorian date (inverse of `days_from_civil`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_unix_epoch() {
        assert_eq!(parse_rfc3339_utc("1970-01-01T00:00:00Z"), Some(0));
    }

    #[test]
    fn parses_a_known_timestamp() {
        // 2000-01-01T00:00:00Z
        assert_eq!(parse_rfc3339_utc("2000-01-01T00:00:00Z"), Some(946_684_800));
    }

    #[test]
    fn applies_utc_offsets() {
        assert_eq!(
            parse_rfc3339_utc("2026-11-28T10:00:00+02:00"),
            parse_rfc3339_utc("2026-11-28T08:00:00Z")
        );
        assert_eq!(
            parse_rfc3339_utc("2026-11-28T05:00:00-03:00"),
            parse_rfc3339_utc("2026-11-28T08:00:00Z")
        );
    }

    #[test]
    fn ignores_fractional_seconds() {
        assert_eq!(
            parse_rfc3339_utc("2026-11-28T10:00:00.123456Z"),
            parse_rfc3339_utc("2026-11-28T10:00:00Z")
        );
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn ordering_is_monotonic() {
        let earlier = parse_rfc3339_utc("2026-11-28T10:00:00Z").expect("parses");
        let later = parse_rfc3339_utc("2026-11-28T10:00:01Z").expect("parses");
        assert!(earlier < later);
    }

    #[test]
    fn handles_leap_days() {
        assert!(parse_rfc3339_utc("2024-02-29T00:00:00Z").is_some());
        assert!(parse_rfc3339_utc("2026-02-29T00:00:00Z").is_none());
    }

    #[test]
    fn rejects_malformed_timestamps() {
        for raw in [
            "",
            "2026-11-28",
            "2026-11-28T10:00:00",
            "2026-13-01T00:00:00Z",
            "2026-11-28T24:00:00Z",
            "2026-11-28T10:60:00Z",
            "2026-11-28T10:00:60Z",
            "2026-11-28T10:00:00Z ",
            "2026-11-28T10:00:00+0200",
            "not-a-timestamp",
        ] {
            assert_eq!(parse_rfc3339_utc(raw), None, "should reject `{raw}`");
        }
    }

    #[test]
    fn absolute_skew_reports_distance_in_seconds() {
        assert_eq!(
            absolute_skew_seconds("2026-11-28T10:00:04Z", "2026-11-28T10:00:03Z"),
            Some(1)
        );
        assert_eq!(
            absolute_skew_seconds("2026-11-28T09:00:04Z", "2026-11-28T10:00:03Z"),
            Some(3_599)
        );
        assert_eq!(absolute_skew_seconds("nope", "2026-11-28T10:00:03Z"), None);
    }

    #[test]
    fn formats_the_unix_epoch() {
        assert_eq!(format_rfc3339_utc(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    #[expect(clippy::expect_used, reason = "test: fixture values are always valid")]
    fn formatting_round_trips_with_parsing() {
        for raw in [
            "1970-01-01T00:00:00Z",
            "2000-02-29T23:59:59Z",
            "2026-11-28T10:00:00Z",
            "2100-12-31T00:00:00Z",
        ] {
            let seconds = parse_rfc3339_utc(raw).expect("parses");
            assert_eq!(format_rfc3339_utc(seconds), raw);
        }
    }

    #[test]
    fn now_is_parseable() {
        let now = now_rfc3339().unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string());
        assert!(
            parse_rfc3339_utc(&now).is_some(),
            "system clock must format as RFC 3339: {now}"
        );
    }
}
