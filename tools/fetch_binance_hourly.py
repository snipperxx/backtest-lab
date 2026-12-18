"""Hourly klines and funding rates for every USDT-margined perpetual.

Source: Binance Vision (https://data.binance.vision), licence CC BY-NC-SA 4.0
plus the Binance Vision Dataset Terms. The output is derived data under the
same licence.

For each symbol with a USDT quote it downloads the monthly 1h kline file of
the first month and the daily 1h files of the second (partial) month, plus
the monthly funding file, checks every archive against Binance's SHA-256
CHECKSUM file, and writes:

  klines_1h_<YYYY-MM>.csv  symbol,open_time,open,high,low,close,quote_volume_k,trades,taker_buy_share

quote_volume_k is the quote (USDT) volume in thousands, rounded to whole USDT;
taker_buy_share is taker-buy base volume / base volume, 4 decimals (empty
when nothing traded). Raw base-unit volumes are not written: for cheap coins
they run to 12 digits, and personal-data scanners mistake 10-digit runs for
phone numbers. Quote volume plus the taker share carry what intraday work needs.
  funding.csv      symbol,funding_time,interval_hours,rate
  manifest.csv     every archive used, with its SHA-256 and row count

Times are written as UTC ISO strings. Symbols without data in the window
are skipped; symbols that stop early (delisted) are kept.

Usage:
  python tools/fetch_binance_hourly.py 2026-11 2026-12-01 2026-12-16 data/binance/hourly
"""
import csv
from decimal import Decimal, ROUND_HALF_EVEN
import datetime as dt
import hashlib
import io
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

BASE = "https://data.binance.vision/data/futures/um"
LIST = "https://s3-ap-northeast-1.amazonaws.com/data.binance.vision?delimiter=/&prefix=data/futures/um/monthly/klines/"
UA = "backtest-lab-data-fetch/0.1"


def get(url: str):
    # Some symbols have non-ASCII names; encode the path, keep the query.
    url = urllib.parse.quote(url, safe=":/?&=%")
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            time.sleep(1 + 2 * attempt)
        except Exception:
            time.sleep(1 + 2 * attempt)
    raise RuntimeError(f"failed: {url}")


def symbols():
    out, marker = [], ""
    while True:
        x = get(LIST + (f"&marker={marker}" if marker else "")).decode()
        found = re.findall(r"<Prefix>data/futures/um/monthly/klines/([^/<]+)/</Prefix>", x)
        out += found
        if "<IsTruncated>true</IsTruncated>" not in x or not found:
            return [s for s in out if s.endswith("USDT")]
        marker = f"data/futures/um/monthly/klines/{found[-1]}/"


def checked(url: str):
    """Archive bytes if it exists and matches its checksum, else None."""
    blob = get(url)
    if blob is None:
        return None
    check = get(url + ".CHECKSUM")
    if check is None:
        raise RuntimeError(f"no checksum for {url}")
    want = check.decode().split()[0]
    have = hashlib.sha256(blob).hexdigest()
    if want != have:
        raise RuntimeError(f"checksum mismatch for {url}")
    return blob, have


def rows_of(blob: bytes):
    with zipfile.ZipFile(io.BytesIO(blob)) as z:
        text = z.read(z.namelist()[0]).decode()
    rows = list(csv.reader(io.StringIO(text)))
    if rows and not rows[0][0].isdigit():
        rows = rows[1:]  # header line
    return rows


def iso(ms: str) -> str:
    t = dt.datetime.fromtimestamp(int(ms) / 1000, tz=dt.timezone.utc)
    return t.strftime("%Y-%m-%dT%H:%M:%SZ")


def one_symbol(sym: str, month: str, days: list):
    urls = [f"{BASE}/monthly/klines/{sym}/1h/{sym}-1h-{month}.zip"]
    urls += [f"{BASE}/daily/klines/{sym}/1h/{sym}-1h-{d}.zip" for d in days]
    klines, manifest = [], []
    for u in urls:
        got = checked(u)
        if got is None:
            continue
        rows = rows_of(got[0])
        manifest.append([u, got[1], len(rows)])
        for r in rows:
            klines.append([sym, iso(r[0]), r[1], r[2], r[3], r[4], r[5], r[7], r[8], r[9]])
    funding = []
    fu = f"{BASE}/monthly/fundingRate/{sym}/{sym}-fundingRate-{month}.zip"
    got = checked(fu) if klines else None
    if got is not None:
        rows = rows_of(got[0])
        manifest.append([fu, got[1], len(rows)])
        for r in rows:
            funding.append([sym, iso(r[0]), r[1], r[2]])
    return sym, klines, funding, manifest


def hourly_row(k):
    """[sym, time, o, h, l, c, volume, quote_volume, trades, taker_buy_volume] -> output row."""
    qv_k = (Decimal(k[7]) / 1000).quantize(Decimal("0.001"), ROUND_HALF_EVEN)
    vol, tbv = Decimal(k[6]), Decimal(k[9])
    share = "" if vol == 0 else str((tbv / vol).quantize(Decimal("0.0001"), ROUND_HALF_EVEN))
    return [k[0], k[1], k[2], k[3], k[4], k[5], str(qv_k), k[8], share]


def main(month: str, first_day: str, last_day: str, out_dir: str):
    d0 = dt.date.fromisoformat(first_day)
    d1 = dt.date.fromisoformat(last_day)
    days = [(d0 + dt.timedelta(days=i)).isoformat() for i in range((d1 - d0).days + 1)]
    syms = symbols()
    print("USDT symbols listed:", len(syms), flush=True)
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    # Each finished symbol is cached, so an interrupted run resumes.
    cache = out / ".cache"
    cache.mkdir(exist_ok=True)
    done = [0]
    started = time.time()

    def cached(sym):
        f = cache / f"{sym}.json"
        if f.exists():
            r = json.loads(f.read_text())
        else:
            r = one_symbol(sym, month, days)
            f.write_text(json.dumps(r))
        done[0] += 1
        if done[0] % 50 == 0:
            print(f"{done[0]}/{len(syms)} symbols, {time.time() - started:.0f} s", flush=True)
        return r

    with ThreadPoolExecutor(max_workers=16) as pool:
        results = list(pool.map(cached, syms))
    kept = [r for r in results if r[1]]
    # One file per calendar month keeps every file well under 100 MB.
    by_month = {}
    for _, k, _, _ in kept:
        for row in k:
            by_month.setdefault(row[1][:7], []).append(row)
    for m, rows in sorted(by_month.items()):
        with (out / f"klines_1h_{m}.csv").open("w", newline="") as f:
            w = csv.writer(f, lineterminator="\n")
            w.writerow(["symbol", "open_time", "open", "high", "low", "close",
                        "quote_volume_k", "trades", "taker_buy_share"])
            w.writerows(hourly_row(r) for r in rows)
    with (out / "funding.csv").open("w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["symbol", "funding_time", "interval_hours", "rate"])
        for _, _, fr, _ in kept:
            w.writerows(fr)
    with (out / "manifest.csv").open("w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["url", "sha256", "rows"])
        for _, _, _, m in kept:
            w.writerows(m)
    print("symbols with data:", len(kept), "kline rows:", sum(len(r[1]) for r in kept),
          "funding rows:", sum(len(r[2]) for r in kept))


if __name__ == "__main__":
    main(*sys.argv[1:5])
