"""Report static RCS sizes and replay costs from matching block stats and proofs."""
import argparse
from collections import defaultdict
import json
from pathlib import Path

SIZES = ("witness_bits", "io_bits", "boolean_targets", "field_targets")
TOTALS = (*SIZES, "vspark_ops")
CHANNELS = ("send_bits", "receive_bits", "channel_bits", "channel_words", "reused_bits",
            "shared_gate_bits", "references", "variable_bits", "mixed_bits")
MEASURES = (*SIZES, "boolean_packs", "tuple_slots", *CHANNELS)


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


def checked_counts(components, counts):
    for c, count in zip(components, counts, strict=True):
        if type(count) is not int or count < 0:
            raise ValueError("expected nonnegative integer call counts")
        yield c, count


def aggregate_counts(components, proofs):
    """Sum matching physical paths before grouping by symbol."""
    totals = [0] * len(components)
    for counts in proofs:
        for i, (_, n) in enumerate(checked_counts(components, counts)):
            totals[i] += n
    return totals


def replay(components, counts, field, layout=None, channels=None):
    """Keep calls per symbol fixed, allowing any physical variant for each call."""
    if field not in MEASURES:
        raise ValueError("expected an additive per-call measure")
    if field == "tuple_slots" and (layout is None or len(layout) != len(components)):
        raise ValueError("tuple slots require matching component layout")
    if field in CHANNELS and (channels is None or len(channels) != len(components)):
        raise ValueError("regenerate stats with matching channel maps")
    calls = defaultdict(int)
    observed = defaultdict(int)
    maximum = defaultdict(int)
    for i, (c, count) in enumerate(checked_counts(components, counts)):
        if field == "boolean_packs":
            # Round each invocation independently, before zero-group pruning.
            size = (c["boolean_targets"] + 63) // 64
        elif field == "tuple_slots":
            size = sum(layout[i]["slots"])
        elif field in CHANNELS:
            size = channels[i].get(field)
            if type(size) is not int or size < 0:
                raise ValueError(f"bad channel measure {field} at component {i}")
        else:
            size = c[field]
        name = c["name"]
        calls[name] += count
        observed[name] += count * size
        # An unused path may be the most expensive one.
        maximum[name] = max(maximum[name], size)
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
    parser.add_argument("--by", choices=MEASURES, default="boolean_targets")
    parser.add_argument(
        "--aggregate", action="store_true",
        help="rank the combined workload across all supplied proofs",
    )
    parser.add_argument("--top", type=int, default=10)
    args = parser.parse_args()
    if args.top < 1:
        parser.error("--top must be positive")
    if args.aggregate and not args.proofs:
        parser.error("--aggregate needs one or more proofs")
    stats = json.loads(args.stats.read_text())
    totals = static_sizes(stats)
    base = static_sizes(json.loads(args.baseline.read_text())) if args.baseline else None
    print("program", "components", len(stats["components"]))
    for key, size in totals.items():
        if base and key in base:
            print(key, size, change(base[key], size))
        else:
            print(key, size)
    inputs = ((path.name, json.loads(path.read_text())["counts"]) for path in args.proofs)
    if args.aggregate:
        counts = aggregate_counts(stats["components"], (values for _, values in inputs))
        inputs = [("aggregate", counts)]
    for label, counts in inputs:
        rows = replay(stats["components"], counts, args.by, stats.get("layout"),
                      stats.get("channels"))
        total = sum(row[2] for row in rows)
        print(label, args.by, total, "fixed_call_upper_bound", sum(row[3] for row in rows))
        if args.by == "channel_bits":
            witness = sum(c["witness_bits"] * n for c, n in zip(stats["components"], counts))
            print("witness_bits", witness, "channel_share", f"{total / witness if witness else 0:.2%}")
        print("symbol calls observed fixed_call_upper_bound share")
        for name, calls, actual, upper in rows[:args.top]:
            share = actual / total if total else 0
            print(name, calls, actual, upper, f"{share:.2%}")


if __name__ == "__main__":
    main()
