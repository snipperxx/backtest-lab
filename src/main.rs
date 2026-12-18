use anyhow::{Context, Result};
use btlab::data::{read_bars, write_bars};
use btlab::engine::{run, Costs, RunConfig};
use btlab::metrics::compute;
use btlab::money::{Money, Qty};
use btlab::nulltest::null_test;
use btlab::rates::RateSeries;
use btlab::strategy::parse_strategy;
use btlab::synth::{generate, Session, SynthConfig, VolModel};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "btlab", about = "Deterministic backtesting with exact money arithmetic")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum Model {
    Gbm,
    Garch,
}

#[derive(Clone, Copy, ValueEnum)]
enum SessionArg {
    Crypto,
    UsEquity,
}

#[derive(clap::Args, Clone)]
struct SynthArgs {
    /// Number of bars
    #[arg(long, default_value_t = 43_200)]
    bars: usize,
    /// Bar length in seconds
    #[arg(long, default_value_t = 60)]
    bar_seconds: i64,
    #[arg(long, default_value = "2025-01-01T00:00Z")]
    start: String,
    #[arg(long, value_enum, default_value_t = SessionArg::Crypto)]
    session: SessionArg,
    #[arg(long, value_enum, default_value_t = Model::Gbm)]
    model: Model,
    /// Long-run annual volatility (0.6 = 60 %)
    #[arg(long, default_value_t = 0.6)]
    vol: f64,
    /// Expected annual return; 0 makes prices a martingale
    #[arg(long, default_value_t = 0.0)]
    drift: f64,
    #[arg(long, default_value_t = 100.0)]
    start_price: f64,
    /// Chance of a jump per bar
    #[arg(long, default_value_t = 0.0)]
    jump_prob: f64,
    #[arg(long, default_value_t = 0.0)]
    jump_mean: f64,
    #[arg(long, default_value_t = 0.0)]
    jump_sd: f64,
    #[arg(long, default_value_t = 1)]
    seed: u64,
}

impl SynthArgs {
    fn config(&self) -> SynthConfig {
        SynthConfig {
            bars: self.bars,
            bar_seconds: self.bar_seconds,
            start: self.start.clone(),
            session: match self.session {
                SessionArg::Crypto => Session::Continuous,
                SessionArg::UsEquity => Session::UsEquity,
            },
            start_price: self.start_price,
            annual_drift: self.drift,
            vol: match self.model {
                Model::Gbm => VolModel::Constant { annual_vol: self.vol },
                Model::Garch => VolModel::Garch { annual_vol: self.vol, alpha: 0.05, beta: 0.93 },
            },
            jump_prob: self.jump_prob,
            jump_mean: self.jump_mean,
            jump_sd: self.jump_sd,
            seed: self.seed,
            ..SynthConfig::default()
        }
    }
}

#[derive(clap::Args, Clone)]
struct CostArgs {
    #[arg(long, default_value = "100000")]
    cash: String,
    /// Commission in basis points
    #[arg(long, default_value_t = 5)]
    fee_bps: i64,
    /// Slippage against the open in basis points
    #[arg(long, default_value_t = 2)]
    slippage_bps: i64,
    /// Order size step, e.g. 1 for shares or 0.001 for BTC
    #[arg(long, default_value = "0.00001")]
    lot_step: String,
}

impl CostArgs {
    fn config(&self) -> Result<RunConfig> {
        Ok(RunConfig {
            initial_cash: Money::parse(&self.cash).context("--cash")?,
            costs: Costs { fee_bps: self.fee_bps, min_fee: Money::ZERO, slippage_bps: self.slippage_bps },
            lot_step: Qty::parse(&self.lot_step).context("--lot-step")?,
            ..RunConfig::default()
        })
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Write synthetic bars to a CSV file
    Synth {
        #[command(flatten)]
        synth: SynthArgs,
        #[arg(long)]
        out: PathBuf,
    },
    /// Backtest a strategy on a bar file
    Run {
        #[arg(long)]
        data: PathBuf,
        /// buy-hold, sma:<bars> or random:<p>:<seed>
        #[arg(long)]
        strategy: String,
        #[command(flatten)]
        costs: CostArgs,
        /// CSV with daily cash rates (e.g. data/macro/treasury_yields.csv)
        #[arg(long)]
        cash_rate: Option<PathBuf>,
        #[arg(long, default_value = "m3")]
        cash_rate_column: String,
        /// Print JSON instead of text
        #[arg(long)]
        json: bool,
    },
    /// Run a strategy on many martingale paths; a positive mean is a bug
    NullTest {
        #[arg(long)]
        strategy: String,
        #[arg(long, default_value_t = 200)]
        paths: usize,
        #[arg(long, default_value_t = 2.0)]
        t_limit: f64,
        #[command(flatten)]
        synth: SynthArgs,
        #[command(flatten)]
        costs: CostArgs,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Synth { synth, out } => {
            let bars = generate(&synth.config())?;
            write_bars(&out, &bars)?;
            println!("wrote {} bars to {}", bars.len(), out.display());
        }
        Cmd::Run { data, strategy, costs, cash_rate, cash_rate_column, json } => {
            let bars = read_bars(&data)?;
            let rates = match cash_rate {
                Some(p) => Some(RateSeries::read_csv(&p, &cash_rate_column)?),
                None => None,
            };
            let mut s = parse_strategy(&strategy)?;
            let result = run(&bars, s.as_mut(), &costs.config()?, rates.as_ref())?;
            let m = compute(&result);
            if json {
                println!("{}", serde_json::to_string_pretty(&m)?);
            } else {
                println!("strategy        {}", m.strategy);
                println!("period          {} .. {} ({} bars, {:.2} years)", m.start, m.end, m.bars, m.years);
                println!("total return    {:+.2} %", 100.0 * m.total_return);
                println!("annual return   {:+.2} %", 100.0 * m.annual_return);
                println!("annual vol      {:.2} %", 100.0 * m.annual_vol);
                println!("max drawdown    {:.2} % ({} .. {})", 100.0 * m.max_drawdown, m.max_drawdown_peak, m.max_drawdown_trough);
                println!("time in market  {:.1} %", 100.0 * m.time_in_market);
                println!("trades          {}", m.trades);
                println!("fees paid       {:.2}", m.fees_paid);
                println!("interest        {:.2}", m.interest_earned);
                println!("final equity    {:.2}", m.final_equity);
            }
        }
        Cmd::NullTest { strategy, paths, t_limit, synth, costs, json } => {
            let report = null_test(&strategy, paths, &synth.config(), &costs.config()?, t_limit)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("strategy       {}", report.strategy);
                println!("paths          {}", report.paths);
                println!("mean return    {:+.4} %", 100.0 * report.mean_return);
                println!("sd of return   {:.4} %", 100.0 * report.sd_return);
                println!("share positive {:.1} %", 100.0 * report.share_positive);
                println!("{}", report.verdict);
            }
        }
    }
    Ok(())
}
