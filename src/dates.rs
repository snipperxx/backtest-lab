//! Dates and times in UTC. A day is a day number (days since 1970-01-01);
//! a time is a Unix timestamp in seconds.

use anyhow::{bail, Result};

pub const SECONDS_PER_DAY: i64 = 86_400;
pub const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;

/// Day number of a proleptic Gregorian date (H. Hinnant's algorithm).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as i32
}

/// Inverse of [`days_from_civil`].
pub fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m as u32, d as u32)
}

/// Parse "YYYY-MM-DD"; impossible dates such as 2023-02-29 are rejected.
pub fn parse_date(s: &str) -> Result<i32> {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        bail!("expected YYYY-MM-DD, got {s:?}");
    }
    let y: i32 = parts[0].parse()?;
    let m: u32 = parts[1].parse()?;
    let d: u32 = parts[2].parse()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        bail!("invalid date {s:?}");
    }
    let z = days_from_civil(y, m, d);
    if civil_from_days(z) != (y, m, d) {
        bail!("invalid date {s:?}");
    }
    Ok(z)
}

pub fn format_date(z: i32) -> String {
    let (y, m, d) = civil_from_days(z);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parse "YYYY-MM-DDTHH:MM:SSZ", "YYYY-MM-DDTHH:MMZ" or a bare date
/// (midnight UTC) into a Unix timestamp.
pub fn parse_time(s: &str) -> Result<i64> {
    let s = s.trim();
    let Some((date, rest)) = s.split_once('T') else {
        return Ok(parse_date(s)? as i64 * SECONDS_PER_DAY);
    };
    let Some(clock) = rest.strip_suffix('Z') else {
        bail!("times must be UTC and end with Z: {s:?}");
    };
    let f: Vec<&str> = clock.split(':').collect();
    if !(2..=3).contains(&f.len()) || f.iter().any(|x| x.len() != 2) {
        bail!("expected HH:MM or HH:MM:SS in {s:?}");
    }
    let h: i64 = f[0].parse()?;
    let m: i64 = f[1].parse()?;
    let sec: i64 = if f.len() == 3 { f[2].parse()? } else { 0 };
    if h > 23 || m > 59 || sec > 59 {
        bail!("invalid time {s:?}");
    }
    Ok(parse_date(date)? as i64 * SECONDS_PER_DAY + h * 3600 + m * 60 + sec)
}

pub fn format_time(ts: i64) -> String {
    let day = ts.div_euclid(SECONDS_PER_DAY) as i32;
    let s = ts.rem_euclid(SECONDS_PER_DAY);
    format!("{}T{:02}:{:02}:{:02}Z", format_date(day), s / 3600, s % 3600 / 60, s % 60)
}

pub fn day_of(ts: i64) -> i32 {
    ts.div_euclid(SECONDS_PER_DAY) as i32
}

/// 0 = Monday ... 6 = Sunday.
pub fn weekday(z: i32) -> u32 {
    (z as i64 + 3).rem_euclid(7) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(parse_date("2000-03-01").unwrap(), 11_017);
        assert_eq!(weekday(0), 3); // Thursday
        assert_eq!(weekday(parse_date("2024-12-16").unwrap()), 0); // Monday
    }

    #[test]
    fn round_trip_over_two_centuries() {
        let start = days_from_civil(1900, 1, 1);
        let end = days_from_civil(2100, 12, 31);
        for z in start..=end {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
    }

    #[test]
    fn rejects_impossible_dates_and_times() {
        assert!(parse_date("2023-02-29").is_err());
        assert!(parse_date("2024-02-29").is_ok());
        assert!(parse_date("2024-13-01").is_err());
        assert!(parse_time("2024-01-01T24:00Z").is_err());
        assert!(parse_time("2024-01-01T10:00").is_err());
    }

    #[test]
    fn times_round_trip() {
        let t = parse_time("2024-03-10T14:31:05Z").unwrap();
        assert_eq!(format_time(t), "2024-03-10T14:31:05Z");
        assert_eq!(parse_time("2024-03-10T14:31Z").unwrap(), t - 5);
        assert_eq!(parse_time("1970-01-02").unwrap(), 86_400);
        assert_eq!(format_time(-1), "1969-12-31T23:59:59Z");
    }
}
