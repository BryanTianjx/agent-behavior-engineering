//! 轨迹时间线工具：RFC 3339 时间戳解析与时间序判定。
//!
//! Conformance 需要判断「事件是否乱序」与「证据与事件的时钟偏差」，
//! 这要求把 `observed_at` 解析为可比较的时间点。本模块只实现所需的最小子集
//! （UTC `Z` 或 `±hh:mm` 偏移、可选小数秒），不引入额外依赖
//! （ABE-ENG-001 §6：依赖面最小、可复现）。
//!
//! 无法解析的时间戳返回 `None`。调用方必须据此给出「无法建立时间序」的诊断，
//! **不得**把不可解析当作「时间一致」（fail-closed）。

/// 解析 RFC 3339 时间戳为 Unix 秒。
///
/// 支持 `YYYY-MM-DDThh:mm:ss[.frac](Z|z|±hh:mm)`；小数秒被忽略（秒级精度足够
/// 判定乱序与时钟偏差）。闰秒（`ss = 60`）不支持，返回 `None` 并交由调用方诊断。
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

/// 两个时间戳之间的绝对偏差（秒）。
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

/// 公历日期 → 自 1970-01-01 起的天数（Howard Hinnant 算法）。
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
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
}
