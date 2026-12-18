//! backtest-lab: a deterministic backtesting engine.
//!
//! Conventions used everywhere:
//! - Money and prices are fixed-point integers (micro-dollars), never floats.
//! - A strategy sees bars up to and including day t and its decision is
//!   filled at the open of day t+1.
//! - Cash earns interest for the calendar days between two bars, at the
//!   rate known on the earlier day.

pub mod data;
pub mod dates;
pub mod engine;
pub mod ledger;
pub mod metrics;
pub mod money;
pub mod nulltest;
pub mod rates;
pub mod strategy;
pub mod synth;
