//! Interest rates for idle cash, e.g. the 3-month Treasury yield.

use crate::dates::{parse_date, SECONDS_PER_DAY};
use crate::money::{div_round, parse_fixed, Money};
use anyhow::{bail, Context, Result};
use std::path::Path;

/// Annual rates by day. A rate is stored in units of 1e-8 of a fraction
/// (so "3.65" percent = 0.0365 = 3_650_000).
#[derive(Clone, Debug, Default)]
pub struct RateSeries {
    points: Vec<(i32, i64)>,
}

impl RateSeries {
    /// Read a CSV with a `date` column and a percent column `column`.
    /// Blank cells (holidays, missing maturities) are skipped.
    pub fn parse_csv(text: &str, column: &str) -> Result<RateSeries> {
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
        let Some(date_ix) = header.iter().position(|h| *h == "date") else {
            bail!("no date column");
        };
        let Some(col_ix) = header.iter().position(|h| *h == column) else {
            bail!("no column {column:?}");
        };
        let mut points: Vec<(i32, i64)> = Vec::new();
        for (i, line) in lines.enumerate() {
            let f: Vec<&str> = line.split(',').collect();
            let cell = f.get(col_ix).map_or("", |c| c.trim());
            if cell.is_empty() {
                continue;
            }
            let day = parse_date(f[date_ix]).with_context(|| format!("line {}", i + 2))?;
            // percent with 6 decimals = fraction in 1e-8
            let rate = parse_fixed(cell, 6).with_context(|| format!("line {}", i + 2))?;
            if let Some(&(last, _)) = points.last() {
                if day <= last {
                    bail!("line {}: dates must increase", i + 2);
                }
            }
            points.push((day, rate));
        }
        Ok(RateSeries { points })
    }

    pub fn read_csv(path: &Path, column: &str) -> Result<RateSeries> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse_csv(&text, column)
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The latest rate dated strictly before the day of `ts`.
    /// A daily yield is published after the close, so the same day's
    /// value is not yet known during that day.
    pub fn known_at(&self, ts: i64) -> Option<i64> {
        let day = ts.div_euclid(SECONDS_PER_DAY) as i32;
        let i = self.points.partition_point(|(d, _)| *d < day);
        if i == 0 {
            None
        } else {
            Some(self.points[i - 1].1)
        }
    }
}

/// Simple interest on positive cash over `seconds` (actual/365).
pub fn interest(cash: Money, rate_e8: i64, seconds: i64) -> Money {
    if cash <= Money::ZERO || seconds <= 0 {
        return Money::ZERO;
    }
    let denom = 365_i128 * SECONDS_PER_DAY as i128 * 100_000_000;
    Money(div_round(cash.0 as i128 * rate_e8 as i128 * seconds as i128, denom))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::parse_time;

    const CSV: &str = "date,m3,y2\n2024-01-02,5.40,4.33\n2024-01-03,,4.30\n2024-01-05,5.38,4.40\n";

    #[test]
    fn uses_only_rates_published_before_today() {
        let r = RateSeries::parse_csv(CSV, "m3").unwrap();
        assert_eq!(r.len(), 2);
        let t = |s| parse_time(s).unwrap();
        assert_eq!(r.known_at(t("2024-01-02T15:00Z")), None);
        assert_eq!(r.known_at(t("2024-01-04T00:00Z")), Some(5_400_000));
        assert_eq!(r.known_at(t("2024-01-05T23:59Z")), Some(5_400_000));
        assert_eq!(r.known_at(t("2024-01-06T00:00Z")), Some(5_380_000));
    }

    #[test]
    fn one_year_of_interest() {
        let cash = Money::from_dollars(100_000);
        assert_eq!(interest(cash, 3_650_000, 365 * SECONDS_PER_DAY), Money::from_dollars(3_650));
        assert_eq!(interest(-cash, 3_650_000, 365 * SECONDS_PER_DAY), Money::ZERO);
    }
}
