//! Summary numbers for a run. Annualisation uses the real elapsed time,
//! so minute, hourly and daily bars, 24/7 or session-only, are all handled
//! the same way.

use crate::dates::{format_time, SECONDS_PER_YEAR};
use crate::engine::RunResult;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Metrics {
    pub strategy: String,
    pub start: String,
    pub end: String,
    pub bars: usize,
    pub years: f64,
    pub bars_per_year: f64,
    pub total_return: f64,
    pub annual_return: f64,
    pub annual_vol: f64,
    pub max_drawdown: f64,
    pub max_drawdown_peak: String,
    pub max_drawdown_trough: String,
    pub time_in_market: f64,
    pub trades: usize,
    pub fees_paid: f64,
    pub interest_earned: f64,
    pub final_equity: f64,
}

/// Largest fall from a running peak, as (fraction, peak index, trough index).
pub fn max_drawdown(values: &[f64]) -> (f64, usize, usize) {
    let mut peak_ix = 0;
    let mut worst = (0.0, 0, 0);
    for (i, &v) in values.iter().enumerate() {
        if v > values[peak_ix] {
            peak_ix = i;
        }
        let dd = v / values[peak_ix] - 1.0;
        if dd < worst.0 {
            worst = (dd, peak_ix, i);
        }
    }
    worst
}

pub fn compute(r: &RunResult) -> Metrics {
    let values: Vec<f64> = r.equity.iter().map(|(_, m)| m.as_f64()).collect();
    let n = values.len();
    let elapsed = (r.equity[n - 1].0 - r.equity[0].0) as f64;
    let years = elapsed / SECONDS_PER_YEAR;
    let bars_per_year = if years > 0.0 { (n - 1) as f64 / years } else { 0.0 };
    let total_return = values[n - 1] / values[0] - 1.0;
    let annual_return = if years > 0.0 { (1.0 + total_return).powf(1.0 / years) - 1.0 } else { 0.0 };
    let rets: Vec<f64> = values.windows(2).map(|w| (w[1] / w[0]).ln()).collect();
    let annual_vol = if rets.len() > 1 {
        let mean = rets.iter().sum::<f64>() / rets.len() as f64;
        let var = rets.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (rets.len() - 1) as f64;
        (var * bars_per_year).sqrt()
    } else {
        0.0
    };
    let (dd, peak, trough) = max_drawdown(&values);
    let in_market = r.exposure.iter().filter(|&&e| e > 0.5).count() as f64 / n as f64;
    Metrics {
        strategy: r.strategy.clone(),
        start: format_time(r.equity[0].0),
        end: format_time(r.equity[n - 1].0),
        bars: n,
        years,
        bars_per_year,
        total_return,
        annual_return,
        annual_vol,
        max_drawdown: dd,
        max_drawdown_peak: format_time(r.equity[peak].0),
        max_drawdown_trough: format_time(r.equity[trough].0),
        time_in_market: in_market,
        trades: r.trades.len(),
        fees_paid: r.fees_paid.as_f64(),
        interest_earned: r.interest_earned.as_f64(),
        final_equity: r.final_equity.as_f64(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawdown_from_highest_peak() {
        let (dd, peak, trough) = max_drawdown(&[100.0, 120.0, 90.0, 130.0, 65.0, 140.0]);
        assert!((dd + 0.5).abs() < 1e-12);
        assert_eq!((peak, trough), (3, 4));
        assert_eq!(max_drawdown(&[1.0, 2.0, 3.0]).0, 0.0);
    }
}
