//! OHLC bars of any length (minute, hour, day) in CSV:
//! `time,open,high,low,close` where `time` is the bar's start in UTC.

use crate::dates::{format_time, parse_time};
use crate::money::Price;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::fmt::Write as _;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bar {
    /// Start of the bar, Unix seconds (UTC).
    pub ts: i64,
    pub open: Price,
    pub high: Price,
    pub low: Price,
    pub close: Price,
}

pub fn parse_bars(text: &str) -> Result<Vec<Bar>> {
    let mut lines = text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let Some((_, header)) = lines.next() else {
        bail!("empty file");
    };
    if header.trim() != "time,open,high,low,close" {
        bail!("expected header time,open,high,low,close, got {header:?}");
    }
    let mut bars = Vec::new();
    for (i, line) in lines {
        let ctx = || format!("line {}", i + 1);
        let f: Vec<&str> = line.split(',').collect();
        if f.len() != 5 {
            bail!("line {}: expected 5 fields", i + 1);
        }
        bars.push(Bar {
            ts: parse_time(f[0]).with_context(ctx)?,
            open: Price::parse(f[1]).with_context(ctx)?,
            high: Price::parse(f[2]).with_context(ctx)?,
            low: Price::parse(f[3]).with_context(ctx)?,
            close: Price::parse(f[4]).with_context(ctx)?,
        });
    }
    validate(&bars)?;
    Ok(bars)
}

/// Times strictly increasing; low <= open, close <= high.
pub fn validate(bars: &[Bar]) -> Result<()> {
    for (i, b) in bars.iter().enumerate() {
        if b.low > b.open.min(b.close) || b.high < b.open.max(b.close) {
            bail!("bar {} ({}): inconsistent open/high/low/close", i, format_time(b.ts));
        }
        if i > 0 && b.ts <= bars[i - 1].ts {
            bail!("bar {} ({}): times must increase", i, format_time(b.ts));
        }
    }
    Ok(())
}

pub fn read_bars(path: &Path) -> Result<Vec<Bar>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    parse_bars(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn bars_to_csv(bars: &[Bar]) -> String {
    let mut s = String::from("time,open,high,low,close\n");
    for b in bars {
        let _ = writeln!(s, "{},{},{},{},{}", format_time(b.ts), b.open, b.high, b.low, b.close);
    }
    s
}

pub fn write_bars(path: &Path, bars: &[Bar]) -> Result<()> {
    std::fs::write(path, bars_to_csv(bars)).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "time,open,high,low,close\n2024-01-02T00:00Z,10,11,9.5,10.5\n2024-01-02T00:01:00Z,10.5,10.8,10.1,10.2\n";

    #[test]
    fn round_trips() {
        let bars = parse_bars(GOOD).unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[1].ts - bars[0].ts, 60);
        assert_eq!(parse_bars(&bars_to_csv(&bars)).unwrap(), bars);
    }

    #[test]
    fn rejects_bad_files() {
        assert!(parse_bars("").is_err());
        assert!(parse_bars("t,o,h,l,c\n").is_err());
        // close above high
        assert!(parse_bars("time,open,high,low,close\n2024-01-02,10,11,9,12\n").is_err());
        // times not increasing
        assert!(parse_bars("time,open,high,low,close\n2024-01-02T00:01Z,10,11,9,10\n2024-01-02T00:00Z,10,11,9,10\n").is_err());
    }
}
