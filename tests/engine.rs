use btlab::data::{parse_bars, Bar};
use btlab::engine::{run, Costs, RunConfig, Side};
use btlab::ledger::Account;
use btlab::money::{notional, Money, Price, Qty};
use btlab::nulltest::{null_test, summarise};
use btlab::rates::RateSeries;
use btlab::strategy::{BuyAndHold, SmaTiming, Strategy};
use btlab::synth::{generate, Rng, SynthConfig, VolModel};

fn free_config() -> RunConfig {
    RunConfig {
        costs: Costs::free(),
        lot_step: Qty::units(1),
        min_trade_weight: 0.0,
        ..RunConfig::default()
    }
}

#[test]
fn books_balance_after_100k_random_trades() {
    let mut rng = Rng::new(7);
    let initial = Money::from_dollars(1_000_000);
    let mut a = Account::new(initial);
    for i in 0..100_000 {
        let price = Price(1 + (rng.next_u64() % 50_000_000_000) as i64); // up to 500 dollars
        let held = a.position("X");
        let fee = Money((rng.next_u64() % 5_000_000) as i64);
        if rng.uniform() < 0.5 || held == Qty::ZERO {
            let qty = Qty(1 + (rng.next_u64() % 300_000_000) as i64);
            let _ = a.buy("X", qty, price, fee, i); // may be refused for lack of cash
        } else {
            let qty = Qty(1 + (rng.next_u64() % held.0 as u64) as i64);
            a.sell("X", qty, price, fee).unwrap();
        }
        if rng.uniform() < 0.01 {
            a.add_interest(Money((rng.next_u64() % 1_000_000) as i64));
        }
    }
    // cash + open cost = initial + realized - fees + interest, exactly
    assert_eq!(
        a.cash() + a.open_cost(),
        initial + a.realized_gross() - a.fees_paid() + a.interest_earned()
    );
}

fn synth(bars: usize, seed: u64) -> Vec<Bar> {
    generate(&SynthConfig { bars, seed, ..Default::default() }).unwrap()
}

#[test]
fn decisions_never_depend_on_later_bars() {
    let bars = synth(5_000, 3);
    let base = run(&bars, &mut SmaTiming { window: 120 }, &free_config(), None).unwrap();
    for cut in [200, 1_000, 3_333] {
        // Replace every bar after `cut` with a different path.
        let other = synth(5_000, 99);
        let mut changed = bars[..=cut].to_vec();
        let scale = bars[cut].close.as_f64() / other[cut].close.as_f64();
        for b in &other[cut + 1..] {
            let s = |p: Price| Price::from_f64_sig(p.as_f64() * scale * 1.37, 6);
            let (o, c) = (s(b.open), s(b.close));
            changed.push(Bar { ts: b.ts, open: o, high: s(b.high).max(o).max(c), low: s(b.low).min(o).min(c), close: c });
        }
        let alt = run(&changed, &mut SmaTiming { window: 120 }, &free_config(), None).unwrap();
        assert_eq!(base.decisions[..=cut], alt.decisions[..=cut], "decision changed before bar {cut}");
        assert_eq!(base.equity[..=cut], alt.equity[..=cut], "equity changed before bar {cut}");
    }
}

const THREE_BARS: &str = "time,open,high,low,close
2025-01-01T00:00Z,100,101,99,100
2025-01-01T00:01Z,110,111,109,110
2025-01-01T00:02Z,120,121,119,120
";

#[test]
fn fills_at_the_next_open_with_costs() {
    let bars = parse_bars(THREE_BARS).unwrap();
    let cfg = RunConfig {
        initial_cash: Money::from_dollars(10_000),
        costs: Costs { fee_bps: 10, min_fee: Money::ZERO, slippage_bps: 5 },
        lot_step: Qty::units(1),
        min_trade_weight: 0.0,
        ..RunConfig::default()
    };
    let r = run(&bars, &mut BuyAndHold, &cfg, None).unwrap();
    // Decided at the first close, filled at the second open: 110 + 5 bps.
    assert_eq!(r.trades.len(), 1);
    let t = &r.trades[0];
    assert_eq!(t.side, Side::Buy);
    assert_eq!(t.price, Price::parse("110.055").unwrap());
    assert_eq!(t.qty, Qty::units(90)); // 91 x 110.055 + fee > 10,000
    let value = notional(t.price, t.qty);
    assert_eq!(t.fee, value.bps(10));
    // First bar: all cash.
    assert_eq!(r.equity[0].1, Money::from_dollars(10_000));
    // Last bar: cash + 90 x 120.
    let cash = Money::from_dollars(10_000) - value - t.fee;
    assert_eq!(r.final_equity, cash + Money::from_dollars(90 * 120));
}

#[test]
fn idle_cash_earns_the_rate_known_the_day_before() {
    let bars = parse_bars(
        "time,open,high,low,close
2025-01-01,100,100,100,100
2026-01-01,100,100,100,100
",
    )
    .unwrap();
    let rates = RateSeries::parse_csv("date,m3\n2024-12-31,3.65\n2025-01-01,99\n", "m3").unwrap();
    struct Cash;
    impl Strategy for Cash {
        fn name(&self) -> String {
            "cash".into()
        }
        fn target_weight(&mut self, _: &[Bar]) -> f64 {
            0.0
        }
    }
    let cfg = RunConfig { initial_cash: Money::from_dollars(100_000), ..free_config() };
    let r = run(&bars, &mut Cash, &cfg, Some(&rates)).unwrap();
    // The 99 % rate is dated 2025-01-01, so it is not known during that day.
    assert_eq!(r.interest_earned, Money::from_dollars(3_650));
}

#[test]
fn rejects_weights_outside_zero_to_one() {
    struct Lever;
    impl Strategy for Lever {
        fn name(&self) -> String {
            "lever".into()
        }
        fn target_weight(&mut self, _: &[Bar]) -> f64 {
            2.0
        }
    }
    let bars = parse_bars(THREE_BARS).unwrap();
    assert!(run(&bars, &mut Lever, &free_config(), None).is_err());
}

fn null_cfg() -> SynthConfig {
    SynthConfig {
        bars: 2_000,
        vol: VolModel::Garch { annual_vol: 0.8, alpha: 0.05, beta: 0.93 },
        jump_prob: 0.001,
        jump_mean: -0.01,
        jump_sd: 0.02,
        ..Default::default()
    }
}

#[test]
fn honest_strategies_pass_the_null_test() {
    let run_cfg = RunConfig::default();
    for spec in ["sma:60", "random:0.01:5"] {
        let report = null_test(spec, 150, &null_cfg(), &run_cfg, 2.0).unwrap();
        assert!(report.t_stat < 2.0, "{spec}: {}", report.verdict);
        assert!(report.mean_return < 0.0, "{spec}: costs should make the mean negative");
    }
}

/// Peeks at the next bar's close: the kind of bug the null test must catch.
struct Peeker {
    future: Vec<Bar>,
}

impl Strategy for Peeker {
    fn name(&self) -> String {
        "peeker".into()
    }
    fn target_weight(&mut self, history: &[Bar]) -> f64 {
        let t = history.len() - 1;
        match self.future.get(t + 1) {
            Some(next) if next.close > next.open => 1.0,
            _ => 0.0,
        }
    }
}

#[test]
fn the_null_test_catches_look_ahead() {
    let run_cfg = RunConfig::default();
    let mut returns = Vec::new();
    for seed in 0..50 {
        let bars = generate(&SynthConfig { seed, ..null_cfg() }).unwrap();
        let mut s = Peeker { future: bars.clone() };
        let r = run(&bars, &mut s, &run_cfg, None).unwrap();
        returns.push(r.final_equity.as_f64() / run_cfg.initial_cash.as_f64() - 1.0);
    }
    let report = summarise("peeker", &returns, 2.0);
    assert!(report.t_stat > 5.0, "{}", report.verdict);
    assert!(report.verdict.starts_with("FAIL"));
}
