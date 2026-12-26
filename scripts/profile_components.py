"""Report static RCS sizes and replay costs from matching block stats and proofs."""
import argparse
from collections import defaultdict
import json
from pathlib import Path

SIZES = ("witness_bits", "io_bits", "boolean_targets", "field_targets")
TOTALS = (*SIZES, "vspark_ops")


def static_sizes(stats):
    # Per-component V-SPARK counts overlap. Only the key knows the union.
    if "total" not in stats:
        raise ValueError("regenerate stats with the program total for shared V-SPARK operations")
    totals = stats["total"]
    components = stats["components"]
    for field in SIZES:
        if totals[field] != sum(c[field] for c in components):
            raise ValueError(f"inconsistent {field} total")
    if not 0 <= totals["vspark_ops"] <= sum(c["vspark_ops"] for c in components):
        raise ValueError("inconsistent V-SPARK operation count")
    result = {field: totals[field] for field in TOTALS}
    # Older timing exports contain only operation counts.
    if "vspark_bytes" in stats:
        size = stats["vspark_bytes"]
        if type(size) is not int or size <= 0:
            raise ValueError("invalid static V-SPARK description size")
        result["vspark_bytes"] = size
    return result


def replay(components, counts, field):
    """Keep calls per symbol fixed, allowing any physical variant for each call."""
    if field not in SIZES:
        raise ValueError("expected an additive per-call measure")
    calls = defaultdict(int)
    observed = defaultdict(int)
    maximum = defaultdict(int)
    for c, count in zip(components, counts, strict=True):
        if type(count) is not int or count < 0:
            raise ValueError("expected nonnegative integer call counts")
        name = c["name"]
        calls[name] += count
        observed[name] += count * c[field]
        # An unused path may be the most expensive one.
        maximum[name] = max(maximum[name], c[field])
    return sorted(
        ((name, n, observed[name], n * maximum[name]) for name, n in calls.items() if n),
        key=lambda row: (-row[2], row[0]),
    )


def change(old, new):
    if not old:
        return "new" if new else "unchanged"
    return f"{100 * (new / old - 1):+.2f}%"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stats", type=Path, help="EVM_BLOCK_STATS with deduplicated totals")
    parser.add_argument("proofs", type=Path, nargs="*", help="proofs from the same build as stats")
    parser.add_argument("--baseline", type=Path, help="earlier stats for static comparison only")
    parser.add_argument("--by", choices=SIZES, default="boolean_targets")
    parser.add_argument("--top", type=int, default=10)
    args = parser.parse_args()
    if args.top < 1:
        parser.error("--top must be positive")
    stats = json.loads(args.stats.read_text())
    totals = static_sizes(stats)
    base = static_sizes(json.loads(args.baseline.read_text())) if args.baseline else None
    print("program", "components", len(stats["components"]))
    for key, size in totals.items():
        if base and key in base:
            print(key, size, change(base[key], size))
        else:
            print(key, size)
    for path in args.proofs:
        rows = replay(stats["components"], json.loads(path.read_text())["counts"], args.by)
        total = sum(row[2] for row in rows)
        print(path.name, args.by, total, "fixed_call_upper_bound", sum(row[3] for row in rows))
        print("symbol calls observed fixed_call_upper_bound share")
        for name, calls, actual, upper in rows[:args.top]:
            share = actual / total if total else 0
            print(name, calls, actual, upper, f"{share:.2%}")


if __name__ == "__main__":
    main()
