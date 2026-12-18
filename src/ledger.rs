//! Cash and positions with FIFO lots. Long-only, no margin (yet).
//!
//! Each lot keeps its own remaining cost, and a partial sale takes a
//! rounded share of it. That way cash + open cost always equals
//! initial cash + realized gains - fees + interest, to the last micro-dollar.

use crate::money::{div_round, notional, Money, Price, Qty};
use anyhow::{bail, Result};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};

/// Units bought together at one price at one time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lot {
    pub qty: Qty,
    pub price: Price,
    /// Remaining purchase cost of `qty` (fees excluded).
    pub cost: Money,
    pub ts: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Account {
    cash: Money,
    lots: BTreeMap<String, VecDeque<Lot>>,
    fees_paid: Money,
    interest_earned: Money,
    realized_gross: Money,
}

impl Account {
    pub fn new(cash: Money) -> Self {
        Account { cash, ..Default::default() }
    }

    pub fn cash(&self) -> Money {
        self.cash
    }

    pub fn fees_paid(&self) -> Money {
        self.fees_paid
    }

    pub fn interest_earned(&self) -> Money {
        self.interest_earned
    }

    /// Realized gain from sales: proceeds minus FIFO cost, before fees.
    pub fn realized_gross(&self) -> Money {
        self.realized_gross
    }

    pub fn position(&self, sym: &str) -> Qty {
        self.lots.get(sym).map_or(Qty::ZERO, |l| l.iter().map(|x| x.qty).sum())
    }

    pub fn lots(&self, sym: &str) -> Vec<Lot> {
        self.lots.get(sym).map_or_else(Vec::new, |l| l.iter().cloned().collect())
    }

    /// Remaining cost of all open lots.
    pub fn open_cost(&self) -> Money {
        self.lots.values().flatten().map(|l| l.cost).sum()
    }

    pub fn buy(&mut self, sym: &str, qty: Qty, price: Price, fee: Money, ts: i64) -> Result<()> {
        if qty <= Qty::ZERO {
            bail!("buy quantity must be positive, got {qty}");
        }
        if fee < Money::ZERO {
            bail!("negative fee");
        }
        let cost = notional(price, qty);
        if cost + fee > self.cash {
            bail!("insufficient cash: need {}, have {}", cost + fee, self.cash);
        }
        self.cash -= cost + fee;
        self.fees_paid += fee;
        self.lots.entry(sym.to_string()).or_default().push_back(Lot { qty, price, cost, ts });
        Ok(())
    }

    /// Sell from the oldest lots first. Returns the gross realized gain.
    pub fn sell(&mut self, sym: &str, qty: Qty, price: Price, fee: Money) -> Result<Money> {
        if qty <= Qty::ZERO {
            bail!("sell quantity must be positive, got {qty}");
        }
        if fee < Money::ZERO {
            bail!("negative fee");
        }
        let held = self.position(sym);
        if qty > held {
            bail!("cannot sell {qty} {sym}: only {held} held (short selling is not supported)");
        }
        let lots = self.lots.get_mut(sym).expect("position checked above");
        let mut remaining = qty;
        let mut cost = Money::ZERO;
        while remaining > Qty::ZERO {
            let front = lots.front_mut().expect("enough units checked above");
            let take = remaining.min(front.qty);
            let take_cost = if take == front.qty {
                front.cost
            } else {
                Money(div_round(front.cost.0 as i128 * take.0 as i128, front.qty.0 as i128))
            };
            cost += take_cost;
            front.cost -= take_cost;
            front.qty -= take;
            remaining -= take;
            if front.qty == Qty::ZERO {
                lots.pop_front();
            }
        }
        if lots.is_empty() {
            self.lots.remove(sym);
        }
        let proceeds = notional(price, qty);
        self.cash += proceeds - fee;
        self.fees_paid += fee;
        let gain = proceeds - cost;
        self.realized_gross += gain;
        Ok(gain)
    }

    pub fn add_interest(&mut self, amount: Money) {
        self.cash += amount;
        self.interest_earned += amount;
    }

    /// Cash plus one symbol's position marked at `price`.
    pub fn equity_single(&self, sym: &str, price: Price) -> Money {
        self.cash + notional(price, self.position(sym))
    }

    /// Cash plus all positions; every held symbol needs a price.
    pub fn equity(&self, prices: &BTreeMap<String, Price>) -> Result<Money> {
        let mut total = self.cash;
        for sym in self.lots.keys() {
            let Some(p) = prices.get(sym) else {
                bail!("no price for held symbol {sym}");
            };
            total += notional(*p, self.position(sym));
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Price {
        Price::parse(s).unwrap()
    }

    #[test]
    fn fifo_gain_uses_oldest_lots() {
        let mut a = Account::new(Money::from_dollars(10_000));
        a.buy("X", Qty::units(10), p("100"), Money::ZERO, 1).unwrap();
        a.buy("X", Qty::units(10), p("120"), Money::ZERO, 2).unwrap();
        let gain = a.sell("X", Qty::units(15), p("130"), Money::ZERO).unwrap();
        // 10 x (130-100) + 5 x (130-120) = 350
        assert_eq!(gain, Money::from_dollars(350));
        let left = a.lots("X");
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].qty, left[0].cost), (Qty::units(5), Money::from_dollars(600)));
    }

    #[test]
    fn refuses_short_sales_and_overdrafts() {
        let mut a = Account::new(Money::from_dollars(1_000));
        assert!(a.buy("X", Qty::units(11), p("100"), Money::ZERO, 0).is_err());
        assert!(a.buy("X", Qty::units(10), p("100"), Money(1), 0).is_err());
        a.buy("X", Qty::units(9), p("100"), Money::from_dollars(1), 0).unwrap();
        assert!(a.sell("X", Qty::units(10), p("100"), Money::ZERO).is_err());
        assert!(a.sell("Y", Qty::units(1), p("100"), Money::ZERO).is_err());
        assert_eq!(a.position("X"), Qty::units(9));
    }

    #[test]
    fn equity_needs_every_price() {
        let mut a = Account::new(Money::from_dollars(1_000));
        a.buy("X", Qty::units(1), p("10"), Money::ZERO, 0).unwrap();
        assert!(a.equity(&BTreeMap::new()).is_err());
        let prices = BTreeMap::from([("X".to_string(), p("12"))]);
        // 990 cash + 1 x 12
        assert_eq!(a.equity(&prices).unwrap(), Money::from_dollars(1_002));
    }
}
