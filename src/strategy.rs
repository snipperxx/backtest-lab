//! Strategies decide a target weight (0 = all cash, 1 = fully invested)
//! from the bars seen so far. The engine fills the decision at the next open.

use crate::data::Bar;
use crate::synth::Rng;
use anyhow::{bail, Result};

pub trait Strategy {
    fn name(&self) -> String;
    /// `history` ends with today's bar; nothing later is visible.
    fn target_weight(&mut self, history: &[Bar]) -> f64;
}

pub struct BuyAndHold;

impl Strategy for BuyAndHold {
    fn name(&self) -> String {
        "buy-hold".into()
    }
    fn target_weight(&mut self, _history: &[Bar]) -> f64 {
        1.0
    }
}

/// Invested while the close is above its simple moving average, in cash
/// otherwise. Stays in cash until `window` bars exist.
pub struct SmaTiming {
    pub window: usize,
}

impl Strategy for SmaTiming {
    fn name(&self) -> String {
        format!("sma:{}", self.window)
    }
    fn target_weight(&mut self, history: &[Bar]) -> f64 {
        if history.len() < self.window {
            return 0.0;
        }
        let tail = &history[history.len() - self.window..];
        let mean = tail.iter().map(|b| b.close.as_f64()).sum::<f64>() / self.window as f64;
        if history.last().expect("non-empty").close.as_f64() > mean {
            1.0
        } else {
            0.0
        }
    }
}

/// Switches between 0 and 1 at random; uses no market information.
pub struct RandomSwitch {
    rng: Rng,
    switch_prob: f64,
    weight: f64,
    seed: u64,
}

impl RandomSwitch {
    pub fn new(switch_prob: f64, seed: u64) -> Self {
        RandomSwitch { rng: Rng::new(seed), switch_prob, weight: 1.0, seed }
    }
}

impl Strategy for RandomSwitch {
    fn name(&self) -> String {
        format!("random:{}:{}", self.switch_prob, self.seed)
    }
    fn target_weight(&mut self, _history: &[Bar]) -> f64 {
        if self.rng.uniform() < self.switch_prob {
            self.weight = 1.0 - self.weight;
        }
        self.weight
    }
}

/// `buy-hold`, `sma:<window>` or `random:<switch_prob>:<seed>`.
pub fn parse_strategy(spec: &str) -> Result<Box<dyn Strategy>> {
    let parts: Vec<&str> = spec.split(':').collect();
    match parts.as_slice() {
        ["buy-hold"] => Ok(Box::new(BuyAndHold)),
        ["sma", w] => {
            let window: usize = w.parse()?;
            if window == 0 {
                bail!("sma window must be at least 1");
            }
            Ok(Box::new(SmaTiming { window }))
        }
        ["random", p, seed] => {
            let p: f64 = p.parse()?;
            if !(0.0..=1.0).contains(&p) {
                bail!("switch probability must be in [0, 1]");
            }
            Ok(Box::new(RandomSwitch::new(p, seed.parse()?)))
        }
        _ => bail!("unknown strategy {spec:?} (use buy-hold, sma:<window> or random:<p>:<seed>)"),
    }
}
