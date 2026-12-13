"""Summarize verified JSONL samples. All timings are milliseconds."""
import collections
import json
import pathlib
import statistics
import sys

PHASES = "pack commit read_or_gp rows mosaic open total verify".split()


def summarize(path):
    data = collections.defaultdict(list)
    samples = [json.loads(line) for line in path.read_text().splitlines()]
    [(n, threads, seed)] = {(r["log_n"], r["threads"], r["seed"]) for r in samples}
    for row in samples:
        fp = row["fingerprints"]
        name = f"gp{fp}" if fp else f'd{len(row["chunks"])}'
        data[name].append(row)
    d = (n + 3) // 4
    expected = {"gp1", "gp2", f"d{d}", f"d{d+1}"}
    if n >= 17:
        expected.add(f"d{d+2}")
    if set(data) != expected:
        raise ValueError(f"missing or unexpected methods in {path}")

    baseline = statistics.median(r["total"] for r in data["gp1"])
    ids = list(range(len(data["gp1"])))
    for key, rows in sorted(data.items()):
        if [r["repeat"] for r in rows] != ids:
            raise ValueError(f"unbalanced repetitions in {path}")

        def med(k):
            return statistics.median(r[k] for r in rows)

        total = med("total")
        mad = statistics.median(abs(r["total"] - total) for r in rows)
        phases = " ".join(f"{med(k):7.2f}" for k in PHASES)
        bits = rows[0]["allocated_bits_per_row"]
        print(
            f"{n:2d} {threads:2d} {seed:4d} {key:3} {bits:3} {phases} "
            f'{mad:6.2f} {total/baseline:5.2f} {int(med("proof_bytes")):7d}'
        )


if __name__ == "__main__":
    print(" n  t seed arm bits    pack  commit read/GP    rows  mosaic    open   total  verify    MAD ratio   bytes")
    for path in sorted(map(pathlib.Path, sys.argv[1:])):
        summarize(path)
