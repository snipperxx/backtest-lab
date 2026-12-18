//! Fixed-point amounts. No floats ever touch the books.
//!
//! - `Money`: cash in micro-dollars (1e-6).
//! - `Price`: price per unit in 1e-8 dollars, so coins priced at
//!   0.00000842 keep all their digits.
//! - `Qty`: units in 1e-8, so fractional coin amounts are exact.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

pub const MONEY_DECIMALS: u32 = 6;
pub const PRICE_DECIMALS: u32 = 8;
pub const QTY_DECIMALS: u32 = 8;
pub const MONEY_SCALE: i64 = 1_000_000;
pub const PRICE_SCALE: i64 = 100_000_000;
pub const QTY_SCALE: i64 = 100_000_000;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Money(pub i64);

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Price(pub i64);

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Qty(pub i64);

/// Integer division of `n` by a positive `d`, rounding half away from zero.
pub fn div_round(n: i128, d: i128) -> i64 {
    assert!(d > 0, "divisor must be positive");
    let q = n / d;
    let r = n % d;
    let q = if 2 * r.abs() >= d { q + n.signum() } else { q };
    i64::try_from(q).expect("fixed-point overflow")
}

/// Parse a decimal string such as "-12.5" into units of 10^-`decimals`.
/// Extra decimals are an error, so no value is silently rounded.
pub fn parse_fixed(s: &str, decimals: u32) -> Result<i64> {
    let s = s.trim();
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let (int_part, frac_part) = body.split_once('.').unwrap_or((body, ""));
    if int_part.is_empty() && frac_part.is_empty() {
        bail!("empty number: {s:?}");
    }
    if !int_part.chars().all(|c| c.is_ascii_digit()) || !frac_part.chars().all(|c| c.is_ascii_digit()) {
        bail!("not a decimal number: {s:?}");
    }
    if frac_part.len() > decimals as usize {
        bail!("more than {decimals} decimals: {s:?}");
    }
    let int_value: i64 = if int_part.is_empty() { 0 } else { int_part.parse()? };
    let frac_value: i64 = if frac_part.is_empty() { 0 } else { frac_part.parse()? };
    let frac_value = frac_value * 10_i64.pow(decimals - frac_part.len() as u32);
    let v = int_value
        .checked_mul(10_i64.pow(decimals))
        .and_then(|x| x.checked_add(frac_value))
        .ok_or_else(|| anyhow::anyhow!("number too large: {s:?}"))?;
    Ok(if neg { -v } else { v })
}

/// Write `v` (units of 10^-`decimals`) with at least `min_shown` decimals
/// and without trailing zeros beyond that.
fn fmt_fixed(v: i64, decimals: u32, min_shown: u32, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let base = 10_u64.pow(decimals);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    let mut frac = format!("{:0width$}", a % base, width = decimals as usize);
    while frac.len() > min_shown as usize && frac.ends_with('0') {
        frac.pop();
    }
    if frac.is_empty() {
        write!(f, "{sign}{}", a / base)
    } else {
        write!(f, "{sign}{}.{frac}", a / base)
    }
}

impl Money {
    pub const ZERO: Money = Money(0);

    pub fn from_dollars(d: i64) -> Money {
        Money(d.checked_mul(MONEY_SCALE).expect("money overflow"))
    }

    pub fn parse(s: &str) -> Result<Money> {
        parse_fixed(s, MONEY_DECIMALS).map(Money)
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64 / MONEY_SCALE as f64
    }

    /// `bps` basis points of this amount, rounded half away from zero.
    pub fn bps(self, bps: i64) -> Money {
        Money(div_round(self.0 as i128 * bps as i128, 10_000))
    }

    pub fn abs(self) -> Money {
        Money(self.0.abs())
    }
}

impl Price {
    pub fn parse(s: &str) -> Result<Price> {
        let p = parse_fixed(s, PRICE_DECIMALS)?;
        if p <= 0 {
            bail!("price must be positive: {s:?}");
        }
        Ok(Price(p))
    }

    /// Round a float price to `sig` significant digits (at least 1e-8),
    /// like an exchange whose tick size follows the price level.
    pub fn from_f64_sig(x: f64, sig: u32) -> Price {
        let x = x.max(1e-8);
        let exp = x.log10().floor() as i32 - sig as i32 + 1;
        let tick_units = 10_f64.powi(exp + PRICE_DECIMALS as i32).max(1.0);
        let units = ((x * PRICE_SCALE as f64) / tick_units).round().max(1.0) * tick_units;
        Price(units as i64)
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64 / PRICE_SCALE as f64
    }

    /// The price moved by `bps` basis points (positive = higher).
    pub fn shifted_bps(self, bps: i64) -> Price {
        Price(div_round(self.0 as i128 * (10_000 + bps) as i128, 10_000).max(1))
    }
}

impl Qty {
    pub const ZERO: Qty = Qty(0);

    pub fn parse(s: &str) -> Result<Qty> {
        parse_fixed(s, QTY_DECIMALS).map(Qty)
    }

    pub fn units(n: i64) -> Qty {
        Qty(n.checked_mul(QTY_SCALE).expect("qty overflow"))
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64 / QTY_SCALE as f64
    }

    /// Round down (towards zero) to a multiple of `step`.
    pub fn floor_to(self, step: Qty) -> Qty {
        assert!(step.0 > 0, "step must be positive");
        Qty(self.0 / step.0 * step.0)
    }
}

/// Value of `qty` units at `price`, rounded to the micro-dollar.
pub fn notional(price: Price, qty: Qty) -> Money {
    let scale = (PRICE_SCALE as i128 * QTY_SCALE as i128) / MONEY_SCALE as i128;
    Money(div_round(price.0 as i128 * qty.0 as i128, scale))
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_fixed(self.0, MONEY_DECIMALS, 2, f)
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_fixed(self.0, PRICE_DECIMALS, 2, f)
    }
}

impl fmt::Display for Qty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_fixed(self.0, QTY_DECIMALS, 0, f)
    }
}

macro_rules! arith {
    ($t:ident) => {
        impl Add for $t {
            type Output = $t;
            fn add(self, o: $t) -> $t {
                $t(self.0.checked_add(o.0).expect("overflow"))
            }
        }
        impl Sub for $t {
            type Output = $t;
            fn sub(self, o: $t) -> $t {
                $t(self.0.checked_sub(o.0).expect("overflow"))
            }
        }
        impl AddAssign for $t {
            fn add_assign(&mut self, o: $t) {
                *self = *self + o;
            }
        }
        impl SubAssign for $t {
            fn sub_assign(&mut self, o: $t) {
                *self = *self - o;
            }
        }
        impl Neg for $t {
            type Output = $t;
            fn neg(self) -> $t {
                $t(-self.0)
            }
        }
        impl std::iter::Sum for $t {
            fn sum<I: Iterator<Item = $t>>(iter: I) -> $t {
                iter.fold($t(0), |a, b| a + b)
            }
        }
    };
}

arith!(Money);
arith!(Qty);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_decimals() {
        assert_eq!(Money::parse("12.5").unwrap(), Money(12_500_000));
        assert_eq!(Money::parse("-0.000001").unwrap(), Money(-1));
        assert_eq!(Money::parse(".25").unwrap(), Money(250_000));
        assert!(Money::parse("1.0000001").is_err());
        assert!(Money::parse("1e5").is_err());
        assert!(Money::parse("").is_err());
        assert_eq!(Price::parse("0.00000842").unwrap(), Price(842));
        // Nine decimals (one more than a Price holds) must be rejected.
        assert!(Price::parse(&format!("0.{}1", "0".repeat(8))).is_err());
        assert!(Price::parse("0").is_err());
        assert_eq!(Qty::parse("0.001").unwrap(), Qty(100_000));
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(div_round(5, 10), 1);
        assert_eq!(div_round(-5, 10), -1);
        assert_eq!(div_round(4, 10), 0);
        assert_eq!(div_round(-4, 10), 0);
        assert_eq!(Money(15).bps(5_000), Money(8));
        assert_eq!(Money(-15).bps(5_000), Money(-8));
    }

    #[test]
    fn notional_keeps_tiny_prices() {
        // 1,000,000 coins at 0.00000842 = 8.42 dollars exactly
        let v = notional(Price::parse("0.00000842").unwrap(), Qty::units(1_000_000));
        assert_eq!(v, Money::parse("8.42").unwrap());
        // 0.001 BTC at 97,123.45
        let v = notional(Price::parse("97123.45").unwrap(), Qty::parse("0.001").unwrap());
        assert_eq!(v, Money::parse("97.12345").unwrap());
    }

    #[test]
    fn formats_for_people() {
        assert_eq!(Money(1_234_565_000).to_string(), "1234.565");
        assert_eq!(Money(-10_000).to_string(), "-0.01");
        assert_eq!(Money::from_dollars(3).to_string(), "3.00");
        assert_eq!(Price(842).to_string(), "0.00000842");
        assert_eq!(Qty::units(5).to_string(), "5");
        assert_eq!(Qty::parse("0.25").unwrap().to_string(), "0.25");
    }

    #[test]
    fn rounds_floats_to_significant_ticks() {
        assert_eq!(Price::from_f64_sig(97_123.456, 6), Price::parse("97123.5").unwrap());
        assert_eq!(Price::from_f64_sig(8.4217e-6, 4), Price::parse("0.00000842").unwrap());
        assert_eq!(Price::from_f64_sig(1e-12, 6), Price(1));
        let p = Price::parse("100").unwrap();
        assert_eq!(p.shifted_bps(5), Price::parse("100.05").unwrap());
        assert_eq!(p.shifted_bps(-5), Price::parse("99.95").unwrap());
    }

    #[test]
    fn floors_quantities_to_lot_steps() {
        let step = Qty::parse("0.001").unwrap();
        assert_eq!(Qty::parse("1.23456").unwrap().floor_to(step), Qty::parse("1.234").unwrap());
        assert_eq!(Qty::parse("7.9").unwrap().floor_to(Qty::units(1)), Qty::units(7));
    }
}
