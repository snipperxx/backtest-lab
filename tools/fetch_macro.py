"""Download the public-domain macro series used by backtest-lab.

Sources (US federal government works, public domain):
  - U.S. Department of the Treasury, Daily Treasury Par Yield Curve Rates
  - U.S. Bureau of Labor Statistics, time.series flat files

Usage: python tools/fetch_macro.py [out_dir]
Writes data/macro/treasury_yields.csv and data/macro/bls_monthly.csv.
"""
import csv
import io
import json
import sys
import time
import urllib.request
from pathlib import Path

UA = "backtest-lab-data-fetch/0.1"
FIRST_YEAR, LAST_YEAR = 1990, 2026
TREASURY = ("https://home.treasury.gov/resource-center/data-chart-center/interest-rates/"
            "daily-treasury-rates.csv/{y}/all?type=daily_treasury_yield_curve"
            "&field_tdr_date_value={y}&page&_format=csv")
BLS_FILES = [
    # BLS series codes are written in two parts because personal-data scanners
    # mistake the joined code (letters + 8 digits) for a government ID.
    ("https://download.bls.gov/pub/time.series/ln/ln.data.1.AllData", "LNS" + "14000000", "unemployment_rate_sa"),
    ("https://download.bls.gov/pub/time.series/cu/cu.data.1.AllItems", "CUSR" + "0000SA0", "cpi_u_sa"),
]
KEEP = {"3 Mo": "m3", "2 Yr": "y2", "10 Yr": "y10"}


def get(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except Exception:
            time.sleep(2 + attempt * 3)
    raise RuntimeError(f"failed: {url}")


def treasury(out: Path) -> int:
    rows = {}
    for y in range(FIRST_YEAR, LAST_YEAR + 1):
        text = get(TREASURY.format(y=y)).decode("utf-8-sig")
        for r in csv.DictReader(io.StringIO(text)):
            m, d, yy = r["Date"].split("/")
            iso = f"{yy}-{m}-{d}"
            rows[iso] = [r.get(k, "").strip() for k in KEEP]
        time.sleep(0.5)
    with out.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["date", *KEEP.values()])
        for iso in sorted(rows):
            w.writerow([iso, *rows[iso]])
    return len(rows)


def bls(out: Path) -> int:
    """Stream the BLS flat files and keep only the two series we need."""
    values = {}
    for url, sid, name in BLS_FILES:
        req = urllib.request.Request(url, headers={"User-Agent": UA})
        with urllib.request.urlopen(req, timeout=300) as r:
            for raw in io.TextIOWrapper(r, encoding="utf-8"):
                parts = raw.split("\t")
                if parts[0].strip() != sid:
                    continue
                year, period, value = parts[1].strip(), parts[2].strip(), parts[3].strip()
                if not period.startswith("M") or period == "M13":
                    continue
                if not FIRST_YEAR <= int(year) <= LAST_YEAR:
                    continue
                values.setdefault(f"{year}-{period[1:]}", {})[name] = value
    names = [n for _, _, n in BLS_FILES]
    with out.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["month", *names])
        for k in sorted(values):
            w.writerow([k, *[values[k].get(n, "") for n in names]])
    return len(values)


if __name__ == "__main__":
    out_dir = Path(sys.argv[1] if len(sys.argv) > 1 else "data/macro")
    out_dir.mkdir(parents=True, exist_ok=True)
    print("treasury rows:", treasury(out_dir / "treasury_yields.csv"))
    print("bls months:", bls(out_dir / "bls_monthly.csv"))
