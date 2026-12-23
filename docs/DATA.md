# Recorded market data (not included)

This repository contains code only. The tests and the demo run on synthetic
prices that `btlab synth` creates from a seed, so no download is needed.

The scripts in `tools/` can build a local `data/` folder from public sources.
That folder is ignored by git. The MIT license of the code does not cover it,
because each source has its own terms:

| Script | Source | Content | Terms |
|---|---|---|---|
| `fetch_binance_hourly.py` | Binance Vision, https://data.binance.vision | hourly klines and funding rates of all USDT-margined perpetuals | CC BY-NC-SA 4.0 and the Binance Vision Dataset Terms |
| `fetch_macro.py` | U.S. Department of the Treasury, U.S. Bureau of Labor Statistics | Treasury yields, unemployment rate, CPI-U | public domain |
| `fetch_gdelt.py` | The GDELT Project, https://www.gdeltproject.org/ | counts and top events per news sector | free use with citation |

## What an importer has to handle

- Binance spot timestamps are in microseconds, futures timestamps in milliseconds.
- Futures files start with a header line, spot files do not.
- The funding interval differs per symbol. Many symbols settle every 4 hours, not every 8.
- Symbols are listed and delisted inside a period, so some series are shorter.
- The BLS values are revised later, and each month is published in the following month.
  A backtest must not use a value before its release date.
- The BLS series have no value for October 2025.
