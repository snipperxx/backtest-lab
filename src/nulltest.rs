//! The "no free lunch" check: run a strategy on many martingale paths.
//!
//! On zero-drift prices with no cash interest, a strategy that only uses
//! the past has an expected profit of zero before costs and below zero
//! after costs. A clearly positive average return means look-ahead or a
//! booking error somewhere.

use crate::engine::{run, RunConfig};
use crate::strategy::parse_strategy;
use crate::synth::{generate, SynthConfig};
use anyhow::Result;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct NullReport {
    pub strategy: String,
    pub paths: usize,
    pub mean_return: f64,
    pub sd_return: f64,
    /// Mean divided by its standard error.
    pub t_stat: f64,
    pub share_positive: f64,
    pub verdict: String,
}

/// Summarise per-path returns. `t_limit` is the largest t-statistic that
/// still counts as "no evidence of a positive expectation".
pub fn summarise(strategy: &str, returns: &[f64], t_limit: f64) -> NullReport {
    let n = returns.len();
    let mean = returns.iter().sum::<f64>() / n as f64;
    let sd = if n > 1 {
        (returns.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt()
    } else {
        0.0
    };
    let t = if sd > 0.0 { mean / (sd / (n as f64).sqrt()) } else { 0.0 };
    let verdict = if t < t_limit {
        format!("PASS: no evidence of a positive expectation (t = {t:.2} < {t_limit})")
    } else {
        format!("FAIL: positive return on martingale prices (t = {t:.2}); look for look-ahead or booking errors")
    };
    NullReport {
        strategy: strategy.to_string(),
        paths: n,
        mean_return: mean,
        sd_return: sd,
        t_stat: t,
        share_positive: returns.iter().filter(|&&r| r > 0.0).count() as f64 / n as f64,
        verdict,
    }
}

/// Run `spec` on `paths` martingale paths (seeds base.seed, base.seed+1, ...).
pub fn null_test(spec: &str, paths: usize, base: &SynthConfig, run_cfg: &RunConfig, t_limit: f64) -> Result<NullReport> {
    anyhow::ensure!(base.annual_drift == 0.0, "the null test needs annual_drift = 0");
    anyhow::ensure!(paths >= 2, "need at least 2 paths");
    let mut returns = Vec::with_capacity(paths);
    for i in 0..paths {
        let cfg = SynthConfig { seed: base.seed + i as u64, ..base.clone() };
        let bars = generate(&cfg)?;
        let mut strategy = parse_strategy(spec)?;
        let result = run(&bars, strategy.as_mut(), run_cfg, None)?;
        returns.push(result.final_equity.as_f64() / run_cfg.initial_cash.as_f64() - 1.0);
    }
    Ok(summarise(spec, &returns, t_limit))
}
