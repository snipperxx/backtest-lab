# Data

Each folder has its own source and licence. None of these files is covered
by the MIT licence of the code.

## Permissions

Every dataset here is used under a licence that grants the right to copy and
redistribute it. Each folder has a `LICENSE.md` that names the source, quotes
the grant, gives the required attribution and lists the changes made:

| Folder | Licence | Permission file |
|---|---|---|
| `binance/` | CC BY-NC-SA 4.0 (Binance Vision Dataset Terms, section 3.1); historical backtesting research and open-source evaluation are named permitted uses (section 4.1) | `binance/LICENSE.md`, full licence text in `binance/LICENSE-CC-BY-NC-SA-4.0.txt` |
| `gdelt/` | GDELT terms: unlimited use and redistribution with a citation | `gdelt/LICENSE.md` |
| `macro/` | US government works, public domain (17 U.S.C. section 105) | `macro/LICENSE.md` |

Attribution: Binance Vision (https://data.binance.vision), CC BY-NC-SA 4.0;
The GDELT Project (https://www.gdeltproject.org/); U.S. Department of the
Treasury; U.S. Bureau of Labor Statistics.

## `macro/` — US government data, public domain

| File | Source | Content |
|---|---|---|
| `treasury_yields.csv` | U.S. Department of the Treasury, Daily Treasury Par Yield Curve Rates (home.treasury.gov) | `date,m3,y2,y10`: 3-month, 2-year and 10-year yields in percent, 1990-01-02 to 2026-12-17 (9,247 days) |
| `bls_monthly.csv` | U.S. Bureau of Labor Statistics, time.series flat files (download.bls.gov) | `month,unemployment_rate_sa,cpi_u_sa`: unemployment rate (CPS, seasonally adjusted) and CPI-U all items (seasonally adjusted); the BLS series codes are in `tools/fetch_macro.py`; 1990-01 to 2026-11 |

Built with `tools/fetch_macro.py`. Works of the U.S. federal government
are in the public domain. Data were taken from the original agencies, not
from FRED, whose terms restrict use for software development.

2025-10 is `-` in both series: BLS published no October 2025 numbers (federal government shutdown).

**Caution:** the BLS values are today's revised numbers, and each month is
published in the following month. A backtest must not use a month's value
before its release date, and the revised value was not known at the time.

## `binance/` — Binance Vision, CC BY-NC-SA 4.0

Raw monthly and daily archives from https://data.binance.vision, unchanged,
each with Binance's `.CHECKSUM` file (SHA-256, all verified).
Licence: Creative Commons Attribution-NonCommercial-ShareAlike 4.0 plus the
Binance Vision Dataset Terms (non-commercial; derived data must keep the
same licence). Attribution: "Data: Binance Vision".

The window is **2026-11-01 to 2026-12-16** (spot to 12-17): recent data only.

| Folder | Content |
|---|---|
| `hourly/klines_1h_2026-11.csv`, `hourly/klines_1h_2026-12.csv` | 1-hour klines of **every USDT-margined perpetual** with data in the window (symbols delisted inside the window are kept), merged from the verified archives by `tools/fetch_binance_hourly.py`. Columns: `symbol,open_time,open,high,low,close,quote_volume_k,trades,taker_buy_share`; `quote_volume_k` = USDT volume in thousands (rounded to whole USDT), `taker_buy_share` = taker-buy base volume / base volume. Raw base-unit volumes are in the original archives |
| `hourly/funding.csv` | funding rates of the same symbols for 2026-11 (December is not published yet: funding comes only as monthly files) |
| `hourly/manifest.csv` | every archive used for the two files above, with its SHA-256 and row count |
| `futures-um/klines-1m` | raw 1-minute klines, BTCUSDT, ETHUSDT, SOLUSDT, DOGEUSDT: 2026-11 (monthly file) and 2026-12-01..16 (daily files) |
| `futures-um/funding-rate` | raw funding files of those four symbols, 2026-11 |
| `futures-um/mark-price-1m` | raw BTCUSDT 1-minute mark-price klines, same days |
| `spot/klines-1m` | raw PEPEUSDT spot 1-minute klines, 2026-11 and 2026-12-01..17 (prices near 0.0000036) |

Binance publishes daily files with a delay of one to two days (on 2026-12-18
the newest futures day was 12-16, the newest spot day 12-17). New days can be
added from the same URL pattern, e.g.
`https://data.binance.vision/data/futures/um/daily/klines/BTCUSDT/1m/BTCUSDT-1m-YYYY-MM-DD.zip`.

Formats differ between files and must be checked when importing:
- spot timestamps are in **microseconds**, futures timestamps in **milliseconds**;
- futures files start with a header line, spot files do not;
- funding-rate files have a `funding_interval_hours` column (exchanges shorten it for some symbols in extreme markets; check `hourly/funding.csv`);
- mark-price klines have zero volume columns;

## `gdelt/` — GDELT Project, free use with citation

A filtered slice of the GDELT 2.0 event table, 2026-11-01 to 2026-12-17 (folder `2026-11-01_to_2026-12-17`, 4,512 updates, none missing),
built with `tools/fetch_gdelt.py` from the 15-minute export files.
GDELT data are "available for unlimited and unrestricted use for any
academic, commercial, or governmental use of any kind without fee" and may
be redistributed with a citation. Citation: The GDELT Project,
https://www.gdeltproject.org/.

Only root events reported by at least 3 sources are kept, sorted into six
sectors by CAMEO event code (conflict, sanctions_coercion, threats_military,
protest, economic_cooperation, diplomacy).

| File | Content |
|---|---|
| `gdelt_counts_15min.csv` | per 15-minute update: all events, and important events per sector |
| `events_<sector>.csv` | per hour: the 5 most-mentioned events of the sector, with actors, countries, place and the domain of the first source |

The tone score (AvgTone) is not included, nor GDELT event ids or full article
URLs. The files list events and outlets only; no article text.
