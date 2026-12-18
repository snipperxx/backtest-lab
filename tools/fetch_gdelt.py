"""Build small, sector-filtered GDELT 2.0 event tables for a date range.

GDELT (https://www.gdeltproject.org/) allows unlimited use and
redistribution with a citation. The raw 15-minute export files are
streamed, filtered and dropped. Only "important" events are kept:
root events (IsRootEvent = 1) reported by at least MIN_SOURCES sources.
Each event is put into at most one sector by its CAMEO code:

  conflict             18 assault, 19 fight, 20 mass violence
  sanctions_coercion   17 coerce, 163 impose embargo / boycott / sanctions
  threats_military     13 threaten, 15 exhibit force posture
  protest              14 protest
  economic_cooperation 0211, 0311, 061, 071 (economic appeals, intents,
                       cooperation, aid)
  diplomacy            04 consult, 05 diplomatic cooperation

Output (in out_dir):
  gdelt_counts_15min.csv            per 15-minute update: important events per sector
  events_<sector>.csv               per hour: the TOP_N most-mentioned events
                                    of that sector, with actors and the domain
                                    of the first source

The AvgTone column is deliberately NOT kept. Neither are GDELT event ids
nor full article URLs: they carry long digit runs (ids, story numbers) that
personal-data scanners mistake for phone numbers, and the domain is enough
to see which outlet reported an event.

Usage: python tools/fetch_gdelt.py 2026-11-01 2026-12-17 data/gdelt/2026-11-01_to_2026-12-17
"""
import csv
import datetime as dt
import io
import sys
import time
import urllib.parse
import urllib.error
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

URL = "https://data.gdeltproject.org/gdeltv2/{stamp}.export.CSV.zip"
UA = "backtest-lab-data-fetch/0.1"
MIN_SOURCES = 3
TOP_N = 5
SECTORS = ["conflict", "sanctions_coercion", "threats_military", "protest",
           "economic_cooperation", "diplomacy"]
ECON_CODES = {"0211", "0311", "061", "071"}


def sector_of(code: str, root: str):
    if root in ("18", "19", "20"):
        return "conflict"
    if root == "17" or code.startswith("163"):
        return "sanctions_coercion"
    if root in ("13", "15"):
        return "threats_military"
    if root == "14":
        return "protest"
    if any(code.startswith(c) for c in ECON_CODES):
        return "economic_cooperation"
    if root in ("04", "05"):
        return "diplomacy"
    return None


def fetch(stamp: str):
    req = urllib.request.Request(URL.format(stamp=stamp), headers={"User-Agent": UA})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            time.sleep(2 + 3 * attempt)
        except Exception:
            time.sleep(2 + 3 * attempt)
    return None


HEADER = ["hour", "first_seen", "event_code", "quad_class", "goldstein", "mentions",
          "sources", "actor1", "actor1_country", "actor2", "actor2_country", "action_country",
          "action_place", "source_domain"]


def main(first: str, last: str, out_dir: str) -> None:
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    t = dt.datetime.fromisoformat(first).replace(tzinfo=dt.timezone.utc)
    end = dt.datetime.fromisoformat(last).replace(tzinfo=dt.timezone.utc) + dt.timedelta(days=1)
    counts_f = (out / "gdelt_counts_15min.csv").open("w", newline="", encoding="utf-8")
    cw = csv.writer(counts_f)
    cw.writerow(["time", "all_events", *SECTORS])
    sector_files = {s: (out / f"events_{s}.csv").open("w", newline="", encoding="utf-8") for s in SECTORS}
    writers = {s: csv.writer(f) for s, f in sector_files.items()}
    for w in writers.values():
        w.writerow(HEADER)

    hour_key = None
    hour_events = {s: {} for s in SECTORS}  # sector -> GDELT event id -> row (id not written)

    def flush():
        for s in SECTORS:
            best = sorted(hour_events[s].values(), key=lambda r: int(r[5]), reverse=True)[:TOP_N]
            for r in best:
                writers[s].writerow(r)
            hour_events[s].clear()

    slots = []
    while t < end:
        slots.append(t)
        t += dt.timedelta(minutes=15)
    files = missing = 0
    pool = ThreadPoolExecutor(max_workers=8)
    # map() keeps the input order, so the output is written in time order.
    blobs = pool.map(lambda s: fetch(s.strftime("%Y%m%d%H%M%S")), slots)
    for slot, blob in zip(slots, blobs):
        iso = slot.strftime("%Y-%m-%dT%H:%M:%SZ")
        key = slot.strftime("%Y-%m-%dT%H:00:00Z")
        if hour_key is not None and key != hour_key:
            flush()
        hour_key = key
        if blob is None:
            missing += 1
            continue
        files += 1
        with zipfile.ZipFile(io.BytesIO(blob)) as z:
            text = z.read(z.namelist()[0]).decode("utf-8", errors="replace")
        rows = [r for r in csv.reader(io.StringIO(text), delimiter="\t") if len(r) == 61]
        counts = dict.fromkeys(SECTORS, 0)
        for r in rows:
            if r[25] != "1" or int(r[32] or 0) < MIN_SOURCES:
                continue
            s = sector_of(r[26], r[28])
            if s is None:
                continue
            counts[s] += 1
            prev = hour_events[s].get(r[0])
            if prev is None or int(r[31] or 0) > int(prev[5]):
                hour_events[s][r[0]] = [key, iso, r[26], r[29], r[30], r[31], r[32],
                                        r[6], r[7], r[16], r[17], r[53], r[52],
                                        urllib.parse.urlsplit(r[60]).hostname or ""]
        cw.writerow([iso, len(rows), *[counts[s] for s in SECTORS]])
        if files % 96 == 0:
            print(iso, "files", files, "missing", missing, flush=True)
    flush()
    pool.shutdown()
    counts_f.close()
    for f in sector_files.values():
        f.close()
    print("done: files", files, "missing", missing)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
