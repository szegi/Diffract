//! Dates as seconds since the Unix epoch.

/// Numbers used as dates: seconds, or milliseconds when large.
pub(super) fn epoch_number(v: f64) -> f64 {
    if v.abs() > 1e11 {
        v / 1000.0
    } else {
        v
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn digits(s: &[u8], from: usize, n: usize) -> Option<i64> {
    let part = s.get(from..from + n)?;
    if !part.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(part).ok()?.parse().ok()
}

/// Seconds since the Unix epoch for common date formats:
/// ISO 8601 (`2026-12-11`, `2026-12-11T09:14:02Z`, with offsets and
/// fractions, or a space instead of `T`), `2026/12/11`, `11.12.2026`,
/// `11/12/2026` (day first) and `11-12-2026`.
pub fn parse_date(s: &str) -> Option<f64> {
    let (date, time) = s.trim().as_bytes().split_at_checked(10)?;
    let midnight = day_number(date)? as f64 * 86_400.0;
    if time.is_empty() {
        return Some(midnight);
    }
    let (seconds, zone) = time_of_day(time)?;
    Some(midnight + seconds - zone_offset(zone)?)
}

/// Days since 1970-01-01 for the ten characters of a date.
fn day_number(date: &[u8]) -> Option<i64> {
    let (y, m, d) = match date {
        [_, _, _, _, a @ (b'-' | b'/'), _, _, b, _, _] if a == b => (
            digits(date, 0, 4)?,
            digits(date, 5, 2)?,
            digits(date, 8, 2)?,
        ),
        [_, _, a @ (b'.' | b'/' | b'-'), _, _, b, _, _, _, _] if a == b => (
            digits(date, 6, 4)?,
            digits(date, 3, 2)?,
            digits(date, 0, 2)?,
        ),
        _ => return None,
    };
    let is_leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + i64::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days).contains(&d).then(|| days_from_civil(y, m, d))
}

/// Seconds since midnight for `T09:14`, `T09:14:02` or `T09:14:02.5`, and
/// the text that follows.
fn time_of_day(time: &[u8]) -> Option<(f64, &[u8])> {
    if !matches!(time, [b'T' | b't' | b' ', _, _, b':', ..]) {
        return None;
    }
    let (hours, minutes) = (digits(time, 1, 2)?, digits(time, 4, 2)?);
    let mut rest = &time[6..];
    let mut seconds = 0.0;
    if rest.first() == Some(&b':') {
        seconds = digits(rest, 1, 2)? as f64;
        rest = &rest[3..];
        if let [b'.' | b',', fraction @ ..] = rest {
            let is_digit = |b: &&u8| b.is_ascii_digit();
            let (digits, after) = fraction.split_at(fraction.iter().take_while(is_digit).count());
            let fraction = format!("0.{}", std::str::from_utf8(digits).ok()?);
            seconds += fraction.parse::<f64>().unwrap_or(0.0);
            rest = after;
        }
    }
    if hours > 23 || minutes > 59 || seconds >= 61.0 {
        return None;
    }
    Some(((hours * 3600 + minutes * 60) as f64 + seconds, rest))
}

/// Seconds east of UTC for `Z`, `+02:00`, `+0200` or `+02`; none means UTC.
fn zone_offset(zone: &[u8]) -> Option<f64> {
    let sign = match zone {
        [] | [b'Z' | b'z', ..] => return Some(0.0),
        [b'+', ..] => 1.0,
        [b'-', ..] => -1.0,
        _ => return None,
    };
    let hours = digits(zone, 1, 2)?;
    let minutes = if zone.get(3) == Some(&b':') {
        digits(zone, 4, 2)?
    } else {
        digits(zone, 3, 2).unwrap_or(0)
    };
    Some(sign * (hours * 3600 + minutes * 60) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_parse() {
        assert_eq!(parse_date("1970-01-02"), Some(86400.0));
        assert_eq!(parse_date("1970-01-01T01:00:00+01:00"), Some(0.0));
        assert_eq!(parse_date("1970-01-01T00:00:01.5Z"), Some(1.5));
        assert_eq!(parse_date("02.01.1970"), Some(86400.0));
        assert_eq!(parse_date("1970/01/02"), Some(86400.0));
        assert!(parse_date("hello world").is_none());
        assert!(parse_date("2026-13-01").is_none());
        assert!(parse_date("12345678").is_none());
        for bad in [
            "2026-02-31",
            "2026-02-29",
            "2026-04-31",
            "2026-01-01T99:99:99Z",
            "2026-01-01T24:00:00Z",
        ] {
            assert!(parse_date(bad).is_none(), "{}", bad);
        }
        assert!(parse_date("2028-02-29").is_some());
    }
}
