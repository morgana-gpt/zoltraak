"""Fit a seven-factor model to verified prover intervals (Python 3.10+ and NumPy)."""
import argparse
import csv
import json
from pathlib import Path

import numpy as np

FACTORS = (
    "permutation_bits", "tuples", "boolean_bits", "witness_bits",
    "field_rows", "keccak", "bigmul",
)


def block_factors(stats, counts):
    totals = [0] * len(FACTORS)
    for c, layout, count in zip(stats["components"], stats["layout"], counts, strict=True):
        row = (
            c["io_bits"], sum(layout["slots"]), c["boolean_targets"], c["witness_bits"],
            c["field_targets"], layout["keccak"], layout.get("mul256", False),
        )
        for j, size in enumerate(row):
            totals[j] += count * size
    return totals


def fit(rows, offsets):
    x = np.array([r[1] for r in rows], dtype=float)
    y = np.array([r[2] for r in rows], dtype=float)
    if offsets:
        # The two programs have different fixed overheads, even at zero work.
        block = np.array([r[0].startswith("block-") for r in rows])
        x = np.column_stack((x, ~block, block))
    scale = np.linalg.norm(x, axis=0)
    if not np.all(scale):
        raise ValueError("at least one factor has no observations")
    coef, _, rank, sv = np.linalg.lstsq(x / scale, y, rcond=None)
    if rank != x.shape[1]:
        raise ValueError("training data do not identify all coefficients")
    return coef / scale, sv[0] / sv[-1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path, help="prover_cost CSV, block labels start with block-")
    parser.add_argument("--stats", type=Path, help="EVM_BLOCK_STATS JSON for additional blocks")
    parser.add_argument("--block", nargs=3, action="append", default=[], metavar=("ID", "MS", "PROOF"))
    parser.add_argument("--holdout", action="append", default=[], help="block ID excluded from fit")
    parser.add_argument("--offsets", action="store_true", help="fit separate block and standalone intercepts")
    args = parser.parse_args()
    with args.csv.open() as f:
        rows = [(r["case"], [int(r[k]) for k in FACTORS], float(r["ms"])) for r in csv.DictReader(f)]
    if args.block:
        if args.stats is None:
            parser.error("--block needs --stats")
        stats = json.loads(args.stats.read_text())
        for name, ms, path in args.block:
            counts = json.loads(Path(path).read_text())["counts"]
            rows.append(("block-" + name, block_factors(stats, counts), float(ms)))
    if any(not np.isfinite(ms) or ms <= 0 for _, _, ms in rows):
        parser.error("expected finite positive times in milliseconds")
    blocks = [r for r in rows if r[0].startswith("block-")]
    held = {"block-" + name for name in args.holdout}
    if held - {r[0] for r in blocks}:
        parser.error("unknown holdout block")
    train = [r for r in rows if r[0] not in held]
    coef, condition = fit(train, args.offsets)
    print(f"train={len(train)} scaled_condition={condition:.2f}")
    slopes = coef[:len(FACTORS)]
    for name, slope in zip(FACTORS, slopes, strict=True):
        print(f"{name:18} {slope * 1e6:.5f} ns/unit")
    if args.offsets:
        print(f"standalone_ms={coef[-2]:.3f} block_ms={coef[-1]:.3f}")
    print("block subset observed_ms predicted_ms error_pct bigmul_ms bigmul_pct_of_prediction")
    for name, x, ms in blocks:
        predicted = x @ slopes + (coef[-1] if args.offsets else 0)
        bigmul = x[-1] * slopes[-1]
        subset = "test" if name in held else "train"
        share = 100 * bigmul / predicted if predicted > 0 else float("nan")
        print(f"{name} {subset} {ms:.2f} {predicted:.2f} {100*(predicted/ms-1):+.2f} "
              f"{bigmul:.2f} {share:.2f}")


if __name__ == "__main__":
    main()
