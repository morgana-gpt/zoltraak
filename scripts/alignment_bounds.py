"""Upper bounds for offset splits. Counts refer to one execution, never a gas limit."""
import argparse
import csv
from pathlib import Path

BOUNDS = Path(__file__).resolve().parents[1] / "docs/benchmarks/rcs-align-bounds.csv"


def max_batches(calls, paths, size):
    """Maximum sum of ceil(n_i / size) over paths with sum n_i = calls."""
    if calls < 0 or paths < 1 or size < 1:
        raise ValueError("expected nonnegative calls, positive paths and batch size")
    occupied = min(calls, paths)
    return occupied + (calls - occupied) // size


def max_popcounts(calls, paths):
    """Maximum sum of popcount(n_i) over the same weak compositions."""
    if calls < 0 or paths < 1:
        raise ValueError("expected nonnegative calls and positive paths")
    total = 0
    while calls:
        # Each path can have one low bit. Fill as many as parity permits.
        low = min(calls, paths)
        low -= (low ^ calls) & 1
        total += low
        calls = (calls - low) // 2
    return total


def envelope(rows):
    """Bound the excess number of nominal 128-instance batches."""
    split = [r for r in rows if r["paths"] > 1]
    if not split:
        return 0, 0
    excess = 0
    smallest = min(r["save_groups"] for r in split)
    if smallest <= 0:
        raise ValueError("every split path must save at least one group")
    for r in split:
        if not 2 <= r["paths"] <= 128:
            raise ValueError("the envelope assumes at most 128 paths per width")
        cost = (r["paths"] - 1) * r["groups"] - r["save_groups"]
        excess += max(0, cost)
    if excess == 0:
        return 0, 0
    blocks = len(split) + (excess + smallest - 1) // smallest
    return excess, 128 * (blocks - 1) + 1


def limits(rows, counts):
    """Upper bounds on descriptors and batches for the selected operations only."""
    tiles = batches = words = 0
    for r, n in zip(rows, counts, strict=True):
        tiles += r["dst_tiles"] * max_popcounts(n, r["paths"])
        batches += r["groups"] * max_batches(n, r["paths"], 128)
        words += r["words"] * n
    return tiles, batches, words


def layouts(path):
    groups = {}
    with path.open(newline="") as f:
        for row in csv.DictReader(f):
            name = row.pop("layout")
            groups.setdefault(name, []).append({k: int(v) for k, v in row.items()})
    for name, rows in groups.items():
        if [r["width"] for r in rows] != list(range(33)):
            raise ValueError(f"missing or unordered widths for {name}")
    return groups


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--table", type=Path, default=BOUNDS)
    parser.add_argument("--counts", type=int, nargs=33, metavar="N",
                        help="fetch count followed by successful counts of PUSH1 to PUSH32")
    args = parser.parse_args()
    header = "layout,max_extra_batches,nonincrease_from_split_calls"
    if args.counts:
        header += ",max_tiles,max_batches,committed_words"
    print(header)
    for name, rows in layouts(args.table).items():
        values = limits(rows, args.counts) if args.counts else ()
        print(name, *envelope(rows), *values, sep=",")


if __name__ == "__main__":
    main()
