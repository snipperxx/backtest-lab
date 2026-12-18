//! The bar-by-bar event loop for one symbol, at any bar length.
//!
//! Order of events in bar t:
//! 1. interest on cash for the time since the last bar (rate known then);
//! 2. the previous decision is filled at this bar's open, with slippage
//!    and fees;
//! 3. the account is marked at this bar's close;
//! 4. the strategy sees bars 0..=t and decides the weight for the next bar.

use crate::data::Bar;
use crate::dates::format_time;
use crate::ledger::Account;
use crate::money::{notional, Money, Price, Qty, QTY_SCALE};
use crate::rates::{interest, RateSeries};
use crate::strategy::Strategy;
use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Costs {
    /// Commission in basis points of the traded value.
    pub fee_bps: i64,
    /// Minimum commission per order.
    pub min_fee: Money,
    /// Fill this many basis points worse than the open.
    pub slippage_bps: i64,
}

impl Costs {
    pub fn free() -> Costs {
        Costs { fee_bps: 0, min_fee: Money::ZERO, slippage_bps: 0 }
    }

    pub fn fee(&self, value: Money) -> Money {
        value.abs().bps(self.fee_bps).max(self.min_fee)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RunConfig {
    pub symbol: String,
    pub initial_cash: Money,
    pub costs: Costs,
    /// Order sizes are whole multiples of this (1 for shares, 0.001 for BTC...).
    pub lot_step: Qty,
    /// Skip rebalancing trades smaller than this share of equity
    /// (a full exit to weight 0 is always done).
    pub min_trade_weight: f64,
}

impl Default for RunConfig {
    fn default() -> Self {
        RunConfig {
            symbol: "ASSET".into(),
            initial_cash: Money::from_dollars(100_000),
            // Binance USDT-M VIP0 taker fee is 5 bps.
            costs: Costs { fee_bps: 5, min_fee: Money::ZERO, slippage_bps: 2 },
            lot_step: Qty(1_000), // 0.00001 units
            min_trade_weight: 0.02,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Trade {
    pub time: String,
    pub side: Side,
    pub qty: Qty,
    pub price: Price,
    pub fee: Money,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunResult {
    pub strategy: String,
    /// (bar start, equity at the bar's close)
    pub equity: Vec<(i64, Money)>,
    /// Weight decided at each close (filled at the next open).
    pub decisions: Vec<f64>,
    /// Share of equity held in the asset at each close.
    pub exposure: Vec<f64>,
    pub trades: Vec<Trade>,
    pub fees_paid: Money,
    pub interest_earned: Money,
    pub realized_gross: Money,
    pub final_equity: Money,
}

pub fn run(bars: &[Bar], strategy: &mut dyn Strategy, cfg: &RunConfig, cash_rate: Option<&RateSeries>) -> Result<RunResult> {
    if bars.is_empty() {
        bail!("no bars");
    }
    if cfg.lot_step <= Qty::ZERO {
        bail!("lot_step must be positive");
    }
    let sym = cfg.symbol.as_str();
    let mut acct = Account::new(cfg.initial_cash);
    let mut pending: Option<f64> = None;
    let mut equity = Vec::with_capacity(bars.len());
    let mut decisions = Vec::with_capacity(bars.len());
    let mut exposure = Vec::with_capacity(bars.len());
    let mut trades = Vec::new();

    for t in 0..bars.len() {
        let bar = &bars[t];
        if t > 0 {
            if let Some(rates) = cash_rate {
                let prev = bars[t - 1].ts;
                if let Some(rate) = rates.known_at(prev) {
                    acct.add_interest(interest(acct.cash(), rate, bar.ts - prev));
                }
            }
        }
        if let Some(w) = pending.take() {
            rebalance(&mut acct, cfg, bar, w, &mut trades)?;
        }
        let eq = acct.equity_single(sym, bar.close);
        equity.push((bar.ts, eq));
        let held = notional(bar.close, acct.position(sym));
        exposure.push(if eq.0 > 0 { held.0 as f64 / eq.0 as f64 } else { 0.0 });

        let w = strategy.target_weight(&bars[..=t]);
        if !w.is_finite() || !(0.0..=1.0).contains(&w) {
            bail!("{}: weight {w} at {} is outside [0, 1]", strategy.name(), format_time(bar.ts));
        }
        decisions.push(w);
        pending = Some(w);
    }

    let final_equity = equity.last().expect("non-empty").1;
    Ok(RunResult {
        strategy: strategy.name(),
        equity,
        decisions,
        exposure,
        trades,
        fees_paid: acct.fees_paid(),
        interest_earned: acct.interest_earned(),
        realized_gross: acct.realized_gross(),
        final_equity,
    })
}

/// Units affordable for `value` at `price`, rounded down to the lot step.
fn units_for(value: Money, price: Price, step: Qty) -> Qty {
    if value <= Money::ZERO {
        return Qty::ZERO;
    }
    // qty = value / price, in 1e-8 units: value(1e-6) * 1e8 * 1e2 / price(1e-8)
    let q = (value.0 as i128 * QTY_SCALE as i128 * 100) / price.0 as i128;
    Qty(i64::try_from(q).expect("qty overflow")).floor_to(step)
}

fn rebalance(acct: &mut Account, cfg: &RunConfig, bar: &Bar, w: f64, trades: &mut Vec<Trade>) -> Result<()> {
    let sym = cfg.symbol.as_str();
    let held = acct.position(sym);
    let equity_open = acct.equity_single(sym, bar.open);
    let target_value = Money((equity_open.0 as f64 * w).floor() as i64);
    let target_qty = if w == 0.0 { Qty::ZERO } else { units_for(target_value, bar.open, cfg.lot_step) };
    let diff = target_qty - held;
    if diff == Qty::ZERO {
        return Ok(());
    }
    let small = (notional(bar.open, Qty(diff.0.abs())).0 as f64) < cfg.min_trade_weight * equity_open.0 as f64;
    if small && target_qty != Qty::ZERO {
        return Ok(());
    }
    let time = format_time(bar.ts);
    if diff > Qty::ZERO {
        let price = bar.open.shifted_bps(cfg.costs.slippage_bps);
        // Largest lot multiple whose cost and fee fit the cash.
        let budget = Money((acct.cash().0 as f64 / (1.0 + cfg.costs.fee_bps as f64 / 10_000.0)).floor() as i64);
        let mut qty = diff.min(units_for(budget, price, cfg.lot_step));
        while qty > Qty::ZERO && notional(price, qty) + cfg.costs.fee(notional(price, qty)) > acct.cash() {
            qty -= cfg.lot_step;
        }
        if qty <= Qty::ZERO {
            return Ok(());
        }
        let fee = cfg.costs.fee(notional(price, qty));
        acct.buy(sym, qty, price, fee, bar.ts)?;
        trades.push(Trade { time, side: Side::Buy, qty, price, fee });
    } else {
        let qty = -diff;
        let price = bar.open.shifted_bps(-cfg.costs.slippage_bps);
        let fee = cfg.costs.fee(notional(price, qty));
        acct.sell(sym, qty, price, fee)?;
        trades.push(Trade { time, side: Side::Sell, qty, price, fee });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_orders_in_lot_steps() {
        let step = Qty::parse("0.001").unwrap();
        let q = units_for(Money::from_dollars(1_000), Price::parse("97000").unwrap(), step);
        assert_eq!(q, Qty::parse("0.01").unwrap()); // 0.0103 floored
        let q = units_for(Money::from_dollars(10), Price::parse("0.00000842").unwrap(), Qty::units(1));
        assert_eq!(q, Qty::units(1_187_648));
    }
}
