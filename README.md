# backtest-lab

A deterministic backtesting engine in Rust, with exact fixed-point money
and a synthetic-data test bench. It works at any bar length, from one
minute to one day, for 24/7 crypto markets and session-based stock markets.

The goal is an engine whose numbers can be trusted: every amount is an
integer, every decision is filled after it is made, and every strategy can
be checked against prices on which no honest strategy can make money.

## What it does today

- **Exact books.** Cash in micro-dollars, prices in 1e-8 dollars (coins at
  0.00000842 keep every digit), quantities in 1e-8 units. FIFO lots keep their
  remaining cost, so `cash + open cost = initial + realized - fees + interest`
  holds to the last micro-dollar (tested over 100,000 random trades).
- **No look-ahead by construction.** A strategy sees bars `0..=t` and its
  target weight is filled at the open of bar `t+1`, with slippage and fees.
  A test replaces all later bars and checks that earlier decisions and equity
  do not change.
- **Synthetic prices with known answers.** GBM or GARCH(1,1) volatility, jumps,
  minute bars, 24/7 or US cash hours with overnight and weekend gaps. With zero
  drift every path is a martingale.
- **Null test.** Runs a strategy on many martingale paths. Before costs the
  expected profit is zero, after costs it is negative; a clearly positive mean
  means look-ahead or a booking error. A test strategy that peeks one bar ahead
  is caught (t > 5).
- **Cash interest** at a daily rate series (e.g. the 3-month Treasury yield),
  using only the rate published before the current day.
- Metrics annualised by real elapsed time: return, volatility, maximum
  drawdown, time in market, trades, fees, interest.

## What it does not do yet

Short selling, leverage and margin; perpetual futures (funding payments,
mark-price liquidation); several symbols at once; order books, queue
position and latency; tick-level fills; taxes; walk-forward evaluation;
importing exchange files (`data/binance` holds raw downloads only).

## Quick start

```sh
cargo test --release
cargo run --release -- synth --bars 100000 --model garch --vol 0.8 --out minutes.csv
cargo run --release -- run --data minutes.csv --strategy sma:240
cargo run --release -- null-test --strategy sma:240 --paths 100 --bars 20000
```

Strategies: `buy-hold`, `sma:<bars>`, `random:<switch probability>:<seed>`.
Costs: `--fee-bps`, `--slippage-bps`, `--lot-step`, `--cash`.
Daily bars: `--bar-seconds 86400`; stock hours: `--session us-equity`.

Bar files are CSV: `time,open,high,low,close`, time = bar start in UTC
(`2025-01-01T00:01:00Z` or a bare date).

## Layout

| Path | Contents |
|---|---|
| `src/money.rs` | fixed-point money, prices, quantities |
| `src/ledger.rs` | account, FIFO lots |
| `src/engine.rs` | event loop, order sizing, costs |
| `src/synth.rs` | random number generator and price models |
| `src/nulltest.rs` | martingale null test |
| `src/rates.rs` | cash interest |
| `src/metrics.rs` | summary numbers |
| `tests/engine.rs` | end-to-end tests |
| `tools/` | scripts that built the data folder |
| `data/` | see `data/README.md` for sources and licences |

## Licence

Code: MIT (see `LICENSE`). The data folder has its own licences, listed in
`data/README.md`, with a `LICENSE.md` in each data folder that shows the
permission: Binance files are CC BY-NC-SA 4.0 (not covered by the MIT
licence), GDELT data is free to use and redistribute with a citation, and
the Treasury and BLS series are US public domain.
