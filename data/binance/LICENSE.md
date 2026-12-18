# Permission for the Binance data in this folder

**Source:** Binance Vision public market data, https://data.binance.vision
(file index: https://github.com/binance/binance-public-data).

**Licence:** Creative Commons Attribution-NonCommercial-ShareAlike 4.0
International (CC BY-NC-SA 4.0). Full text: `LICENSE-CC-BY-NC-SA-4.0.txt`
in this folder, also at https://creativecommons.org/licenses/by-nc-sa/4.0/legalcode.

**Grant.** The Binance Vision Dataset Terms (version 1.0,
https://github.com/binance/binance-public-data/blob/master/TERMS_AND_CONDITIONS.md)
state in section 3.1 that the datasets are provided under CC BY-NC-SA 4.0.
Section 2 of that licence grants a worldwide, royalty-free licence to
reproduce and share the material and to produce and share adapted material
for non-commercial purposes. Section 4.1 of the Dataset Terms names the
permitted uses, among them algorithmic historical backtesting for personal
non-production research and non-commercial open-source data science
evaluations. This repository uses the data for exactly that: historical
backtesting research in an open-source project, with no live trading, no
order generation and no signal distribution (section 4.2).

**Attribution.** Data: Binance Vision (https://data.binance.vision),
licensed under CC BY-NC-SA 4.0.

**Changes made** (CC BY-NC-SA 4.0, section 3(a)(1)(B)):
- `futures-um/` and `spot/` hold the original archives unchanged, each with
  Binance's own `.CHECKSUM` file.
- `hourly/` is adapted material: the 1-hour kline and funding archives of all
  USDT-margined perpetuals merged into CSV files by
  `tools/fetch_binance_hourly.py`; timestamps converted to UTC ISO strings;
  quote volume expressed in thousands of USDT; base volumes replaced by the
  taker-buy share. `hourly/manifest.csv` lists every source archive with its
  SHA-256.

**ShareAlike** (section 3(b); Dataset Terms 4.5): the adapted files in
`hourly/` are licensed under the same CC BY-NC-SA 4.0 licence.

The MIT licence at the repository root covers the code only, not this data.
