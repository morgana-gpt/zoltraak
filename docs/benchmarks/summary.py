"""Print per-case medians and the middle 50% of total times, excluding warmup."""

import csv
import statistics
import sys
from collections import defaultdict
from pathlib import Path


def summarize(path):
    cases = defaultdict(list)
    with path.open(newline="") as source:
        for row in csv.DictReader(source):
            if int(row["trial"]) > 0:
                if "witness_ms" in row and "pack_ms" in row:
                    row["witness_pack_ms"] = float(row["witness_ms"]) + float(row["pack_ms"])
                cases[row.get("dsl", "mixer"), row["backend"]].append(row)

    print(path.name)
    for (dsl, backend), rows in sorted(cases.items()):
        fields = [s for s in rows[0] if s.endswith("_ms") or s == "proof_bytes"]
        print(f"  {dsl} {backend} ({len(rows)} trials)")
        for field in fields:
            sample = [float(row[field]) for row in rows]
            median = statistics.median(sample)
            line = f"    {field:<15} {median:9.2f}"
            if field == "total_ms" and len(sample) >= 4:
                q1, _, q3 = statistics.quantiles(sample)
                line += f"  IQR {q1:.2f} to {q3:.2f}"
            print(line)


if __name__ == "__main__":
    files = list(map(Path, sys.argv[1:])) or sorted(Path(__file__).parent.glob("*.csv"))
    for path in files:
        summarize(path)
