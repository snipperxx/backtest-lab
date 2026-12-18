//! Synthetic minute (or longer) bars with known properties.
//!
//! With `annual_drift = 0` every path is a martingale: the expected next
//! price equals the current one, at every bar boundary. No strategy that
//! only uses the past can earn a positive expected profit on such prices,
//! so a backtest that shows one is looking into the future or mis-booking.

use crate::data::Bar;
use crate::dates::{day_of, parse_time, weekday, SECONDS_PER_DAY, SECONDS_PER_YEAR};
use crate::money::Price;
use serde::{Deserialize, Serialize};

/// xoshiro256** seeded through splitmix64: small, fast and the same on
/// every platform, so a seed always gives the same path.
#[derive(Clone, Debug)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut x = seed;
        let mut next = || {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        Rng { s: [next(), next(), next(), next()] }
    }

    pub fn next_u64(&mut self) -> u64 {
        let r = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        r
    }

    /// Uniform in [0, 1).
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Standard normal (Box-Muller).
    pub fn normal(&mut self) -> f64 {
        let u1 = 1.0 - self.uniform();
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum VolModel {
    /// Constant volatility (geometric Brownian motion).
    Constant { annual_vol: f64 },
    /// GARCH(1,1) per bar, with the given long-run annual volatility.
    Garch { annual_vol: f64, alpha: f64, beta: f64 },
}

/// When bars exist.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Session {
    /// Every bar, every day (crypto).
    Continuous,
    /// Monday to Friday 14:30-21:00 UTC (US cash hours, daylight saving
    /// ignored). The night and weekend are one gap before the first bar.
    UsEquity,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SynthConfig {
    pub bars: usize,
    pub bar_seconds: i64,
    pub start: String,
    pub session: Session,
    pub start_price: f64,
    /// Significant digits of generated prices (tick size follows the level).
    pub price_digits: u32,
    /// Expected arithmetic return per year (0 = martingale).
    pub annual_drift: f64,
    pub vol: VolModel,
    /// UsEquity only: variance of the closed hours, in "trading days".
    pub gap_variance_days: f64,
    /// Chance per bar of a jump, and the jump's log-size.
    pub jump_prob: f64,
    pub jump_mean: f64,
    pub jump_sd: f64,
    pub seed: u64,
}

impl Default for SynthConfig {
    fn default() -> Self {
        SynthConfig {
            bars: 43_200, // 30 days of minutes
            bar_seconds: 60,
            start: "2025-01-01T00:00Z".into(),
            session: Session::Continuous,
            start_price: 100.0,
            price_digits: 6,
            annual_drift: 0.0,
            vol: VolModel::Constant { annual_vol: 0.6 },
            gap_variance_days: 0.3,
            jump_prob: 0.0,
            jump_mean: 0.0,
            jump_sd: 0.0,
            seed: 1,
        }
    }
}

const US_OPEN: i64 = 14 * 3600 + 30 * 60;
const US_CLOSE: i64 = 21 * 3600;

impl SynthConfig {
    /// Bars in one year of this session (used to scale volatility).
    pub fn bars_per_year(&self) -> f64 {
        match self.session {
            Session::Continuous => SECONDS_PER_YEAR / self.bar_seconds as f64,
            Session::UsEquity => 252.0 * ((US_CLOSE - US_OPEN) / self.bar_seconds) as f64,
        }
    }

    fn in_session(&self, ts: i64) -> bool {
        match self.session {
            Session::Continuous => true,
            Session::UsEquity => {
                let sec = ts.rem_euclid(SECONDS_PER_DAY);
                weekday(day_of(ts)) < 5 && (US_OPEN..US_CLOSE).contains(&sec) && sec + self.bar_seconds <= US_CLOSE
            }
        }
    }

    fn next_slot(&self, ts: i64) -> i64 {
        let mut t = ts;
        while !self.in_session(t) {
            t += self.bar_seconds;
        }
        t
    }
}

pub fn generate(cfg: &SynthConfig) -> anyhow::Result<Vec<Bar>> {
    anyhow::ensure!(cfg.bar_seconds > 0 && SECONDS_PER_DAY % cfg.bar_seconds == 0, "bar_seconds must divide a day");
    anyhow::ensure!(cfg.start_price > 0.0, "start_price must be positive");
    let start = parse_time(&cfg.start)?;
    anyhow::ensure!(start % cfg.bar_seconds == 0, "start must be on a bar boundary");
    let per_year = cfg.bars_per_year();
    let (annual_vol, alpha, beta) = match cfg.vol {
        VolModel::Constant { annual_vol } => (annual_vol, 0.0, 0.0),
        VolModel::Garch { annual_vol, alpha, beta } => {
            anyhow::ensure!(alpha >= 0.0 && beta >= 0.0 && alpha + beta < 1.0, "GARCH needs alpha + beta < 1");
            (annual_vol, alpha, beta)
        }
    };
    let long_run_var = annual_vol * annual_vol / per_year;
    let omega = long_run_var * (1.0 - alpha - beta);
    let mu = (1.0 + cfg.annual_drift).ln() / per_year;
    let bars_per_day = match cfg.session {
        Session::Continuous => SECONDS_PER_DAY as f64 / cfg.bar_seconds as f64,
        Session::UsEquity => ((US_CLOSE - US_OPEN) / cfg.bar_seconds) as f64,
    };
    // Keeps the expected price unchanged by jumps.
    let jump_comp = cfg.jump_prob * ((cfg.jump_mean + 0.5 * cfg.jump_sd * cfg.jump_sd).exp() - 1.0);

    let mut rng = Rng::new(cfg.seed);
    let mut var = long_run_var;
    let mut prev_shock = 0.0_f64;
    let mut price = cfg.start_price;
    let mut ts = cfg.next_slot(start);
    let mut bars = Vec::with_capacity(cfg.bars);
    for i in 0..cfg.bars {
        if i > 0 {
            ts = cfg.next_slot(ts + cfg.bar_seconds);
        }
        // A gap before the first bar of each session (equity only).
        let gapped = i > 0 && ts - bars.last().map_or(ts, |b: &Bar| b.ts) > cfg.bar_seconds;
        let open = if gapped {
            let gap_var = cfg.gap_variance_days * long_run_var * bars_per_day;
            price * (-0.5 * gap_var + gap_var.sqrt() * rng.normal()).exp()
        } else {
            price
        };
        if alpha + beta > 0.0 {
            var = omega + alpha * prev_shock * prev_shock + beta * var;
        }
        let shock = var.sqrt() * rng.normal();
        prev_shock = shock;
        let jump = if rng.uniform() < cfg.jump_prob {
            cfg.jump_mean + cfg.jump_sd * rng.normal()
        } else {
            0.0
        };
        let close = open * (mu - 0.5 * var + shock + jump - jump_comp).exp();
        // A rough intrabar range; good enough until tick data replaces it.
        let range = 0.5 * var.sqrt();
        let high = open.max(close) * (range * rng.normal().abs()).exp();
        let low = open.min(close) * (-range * rng.normal().abs()).exp();

        let o = Price::from_f64_sig(open, cfg.price_digits);
        let c = Price::from_f64_sig(close, cfg.price_digits);
        let h = Price::from_f64_sig(high, cfg.price_digits).max(o).max(c);
        let l = Price::from_f64_sig(low, cfg.price_digits).min(o).min(c);
        bars.push(Bar { ts, open: o, high: h, low: l, close: c });
        price = close;
    }
    Ok(bars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::validate;

    #[test]
    fn same_seed_same_path() {
        let cfg = SynthConfig { bars: 5_000, ..Default::default() };
        assert_eq!(generate(&cfg).unwrap(), generate(&cfg).unwrap());
        let other = SynthConfig { seed: 2, ..cfg.clone() };
        assert_ne!(generate(&cfg).unwrap(), generate(&other).unwrap());
    }

    #[test]
    fn continuous_minutes_have_no_holes() {
        let bars = generate(&SynthConfig { bars: 3_000, ..Default::default() }).unwrap();
        validate(&bars).unwrap();
        assert!(bars.windows(2).all(|w| w[1].ts - w[0].ts == 60));
    }

    #[test]
    fn equity_session_skips_nights_and_weekends() {
        let cfg = SynthConfig {
            bars: 390 * 6,
            session: Session::UsEquity,
            start: "2025-01-03T00:00Z".into(), // a Friday
            vol: VolModel::Garch { annual_vol: 0.25, alpha: 0.05, beta: 0.9 },
            jump_prob: 0.001,
            jump_mean: -0.02,
            jump_sd: 0.02,
            ..Default::default()
        };
        let bars = generate(&cfg).unwrap();
        validate(&bars).unwrap();
        for b in &bars {
            let sec = b.ts.rem_euclid(SECONDS_PER_DAY);
            assert!(weekday(day_of(b.ts)) < 5);
            assert!((US_OPEN..US_CLOSE).contains(&sec));
        }
        // Friday's 390 bars, then Monday
        assert_eq!(crate::dates::format_time(bars[390].ts), "2025-01-06T14:30:00Z");
    }

    #[test]
    fn tiny_prices_keep_their_digits() {
        let cfg = SynthConfig { bars: 2_000, start_price: 0.0000093, price_digits: 3, ..Default::default() };
        let bars = generate(&cfg).unwrap();
        validate(&bars).unwrap();
        assert!(bars.iter().all(|b| b.close.0 >= 1 && b.close.0 < 10_000));
    }

    #[test]
    fn normal_has_unit_variance() {
        let mut rng = Rng::new(42);
        let n = 200_000;
        let xs: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
        let mean = xs.iter().sum::<f64>() / n as f64;
        let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((var - 1.0).abs() < 0.01, "var {var}");
    }

    #[test]
    fn zero_drift_keeps_expected_price() {
        // Average of P_end / P_start over many paths should be 1.
        let n = 2000;
        let mut ratios = Vec::with_capacity(n);
        for seed in 0..n as u64 {
            let cfg = SynthConfig {
                bars: 1_440,
                seed,
                vol: VolModel::Constant { annual_vol: 0.8 },
                jump_prob: 0.002,
                jump_mean: -0.01,
                jump_sd: 0.01,
                ..Default::default()
            };
            let bars = generate(&cfg).unwrap();
            ratios.push(bars.last().unwrap().close.as_f64() / cfg.start_price);
        }
        let mean = ratios.iter().sum::<f64>() / n as f64;
        let sd = (ratios.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
        let se = sd / (n as f64).sqrt();
        assert!((mean - 1.0).abs() < 4.0 * se, "mean {mean}, se {se}");
    }
}
