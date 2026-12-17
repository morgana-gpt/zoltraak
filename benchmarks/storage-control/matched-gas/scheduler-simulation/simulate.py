#!/usr/bin/env python3
"""Ordered-row scheduling model. No prover, key, witness, matrix or timer run."""
import csv
import hashlib
import heapq
import itertools
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
INPUT = HERE.parent / "analysis"
WORKERS = 24


def ceildiv(n, d):
    return (n + d - 1) // d


def weighted_ranges(weights, workers):
    """At most 4P nonempty contiguous ranges, no row split or reordering.

    Prefix targets differ by at most one. A row crossing several targets only
    closes one range; those targets are skipped without creating empty ranges.
    q*j + min(j, remainder) is at most total, avoiding total*j overflow in a
    bounded integer implementation.
    """
    if not weights:
        return []
    weights = [max(1, weight) for weight in weights]
    jobs = min(len(weights), max(1, 4 * max(1, workers)))
    total = sum(weights)
    quotient, remainder = divmod(total, jobs)

    def target(j):
        return quotient * j + min(j, remainder)

    start = prefix = 0
    next_target = 1
    ranges = []
    for i, weight in enumerate(weights):
        prefix += weight
        if i + 1 < len(weights) and next_target < jobs and prefix >= target(next_target):
            ranges.append((start, i + 1))
            start = i + 1
            while next_target < jobs and prefix >= target(next_target):
                next_target += 1
    ranges.append((start, len(weights)))
    assert all(start < end for start, end in ranges)
    assert ranges[0][0] == 0 and ranges[-1][1] == len(weights)
    assert all(a[1] == b[0] for a, b in zip(ranges, ranges[1:]))
    assert len(ranges) <= jobs
    costs = [sum(weights[start:end]) for start, end in ranges]
    assert sum(costs) == total
    assert max(costs) <= ceildiv(total, jobs) + max(weights) - 1
    return ranges


def guided_queue(costs, workers):
    """Current claim law with fresh counter reads and equal-speed ready workers.

    The real pool permits stale reads and workers joining late. This model does
    not reconstruct actual claims, cache effects, allocations or wall time.
    """
    workers = max(1, workers)
    prefix = [0, *itertools.accumulate(costs)]
    next_task = 0
    queue = [(0, worker) for worker in range(workers)]
    heapq.heapify(queue)
    loads = [0] * workers
    claims = []
    while next_task < len(costs):
        finished_at, worker = heapq.heappop(queue)
        batch = max(1, min(4096, (len(costs) - next_task) // (workers * 4)))
        end = min(len(costs), next_task + batch)
        work = prefix[end] - prefix[next_task]
        claims.append((next_task, end, work, worker))
        loads[worker] += work
        next_task = end
        heapq.heappush(queue, (finished_at + work, worker))
    makespan = max((finish for finish, _ in queue), default=0)
    total = sum(costs)
    assert sum(loads) == total
    assert makespan == max(loads, default=0)
    return {"proxy_total": total, "proxy_makespan": makespan,
        "proxy_ideal": total / workers, "proxy_efficiency": total / (workers * makespan) if makespan else 1,
        "workers": workers, "jobs": len(costs), "claims": len(claims),
        "largest_claim_proxy": max((c[2] for c in claims), default=0),
        "worker_proxy_loads": loads,
        "claim_job_sizes": sorted(set(c[1] - c[0] for c in claims)),
        "largest_job_proxy": max(costs, default=0), "smallest_job_proxy": min(costs, default=0)}


def edges():
    cases = [[], [0], [1], [0] * 99, [1] * 99, [1, 1, 10**9, 1, 1],
        [10**9, 1, 1], [1, 1, 10**9], [1, 10**6] * 100,
        [2**64 - 1] * 200, list(range(257))]
    report = []
    for workers in [0, 1, 2, 24, 100]:
        for index, weights in enumerate(cases):
            ranges = weighted_ranges(weights, workers)
            normalized = [max(1, w) for w in weights]
            assert [i for a, b in ranges for i in range(a, b)] == list(range(len(weights)))
            result = guided_queue([sum(normalized[a:b]) for a, b in ranges], workers)
            report.append({"case": index, "workers": workers, "rows": len(weights),
                "ranges": len(ranges), "total": result["proxy_total"],
                "max_row": max(normalized, default=0)})
    return report


def main():
    rows = list(csv.DictReader((INPUT / "active-components.csv").open()))
    summary = json.loads((INPUT / "summary.json").read_text())
    results, summary_rows = [], []
    for case in summary:
        label = case["label"]
        components = sorted((row for row in rows if row["case"] == label), key=lambda row: int(row["id"]))
        # Native instance-axis rows are absent in these five cases. Bus rows
        # have a different number and order and are not silently mixed into the
        # dominant Boolean row model.
        assert not any(int(row["native_channel_width"]) for row in components)
        bit_components = [(int(row["id"]), int(row["bit_channel_width"]), int(row["visits"]))
                          for row in components if int(row["bit_channel_width"])]
        assert sum(width for _, width, _ in bit_components) == case["active_static_boolean_rows"]
        per_case = []
        for depth in range(case["global_instance_bits"]):
            lengths = [max(1, ceildiv(count, 1 << depth))
                       for _, width, count in bit_components for _ in range(width)]
            ranges = weighted_ranges(lengths, WORKERS)
            target = sum(lengths) / min(len(lengths), 4 * WORKERS)
            range_weights = [sum(lengths[a:b]) for a, b in ranges]
            for operation in ["length_proxy", "message_even_entries", "bind_pairs"]:
                # Before depth 3 the Boolean bind updates a small lookup,
                # not the dense per-row vectors. Do not model nonexistent work.
                if operation == "bind_pairs" and depth < 3:
                    continue
                costs = (lengths if operation == "length_proxy" else
                         [2 * ceildiv(n, 2) for n in lengths] if operation == "message_even_entries" else
                         [ceildiv(n, 2) for n in lengths])
                row_or_chunk_jobs = costs if operation != "bind_pairs" else [sum(costs[i:i+16]) for i in range(0, len(costs), 16)]
                original = guided_queue(row_or_chunk_jobs, WORKERS)
                weighted = guided_queue([sum(costs[a:b]) for a, b in ranges], WORKERS)
                assert original["proxy_total"] == weighted["proxy_total"]
                record = {"case": label, "round": depth, "operation": operation,
                    "representation": "packed_boolean" if depth < 3 else "dense_abc",
                    "rows": len(lengths), "max_length": max(lengths),
                    "range_count": len(ranges), "range_target_length_proxy": target,
                    "range_min_length_proxy": min(range_weights),
                    "range_max_length_proxy": max(range_weights),
                    "range_max_over_target": max(range_weights) / target,
                    "largest_unsplittable_row_over_target": max(lengths) / target,
                    "original": original, "weighted": weighted,
                    "modeled_makespan_ratio_original_over_weighted": original["proxy_makespan"] / weighted["proxy_makespan"]}
                results.append(record)
                per_case.append(record)
        for operation in ["length_proxy", "message_even_entries", "bind_pairs"]:
            selected = [row for row in per_case if row["operation"] == operation]
            original_sum = sum(row["original"]["proxy_makespan"] for row in selected)
            weighted_sum = sum(row["weighted"]["proxy_makespan"] for row in selected)
            summary_rows.append({"case": label, "operation": operation,
                "rounds": len(selected), "original_proxy_sum": original_sum,
                "weighted_proxy_sum": weighted_sum,
                "modeled_ratio": original_sum / weighted_sum,
                "original_efficiency": sum(row["original"]["proxy_total"] for row in selected) / (WORKERS * original_sum),
                "weighted_efficiency": sum(row["weighted"]["proxy_total"] for row in selected) / (WORKERS * weighted_sum),
                "largest_range_over_target": max(row["range_max_over_target"] for row in selected)})
    (HERE / "simulation.json").write_text(json.dumps(results, indent=2) + "\n")
    (HERE / "edge-cases.json").write_text(json.dumps(edges(), indent=2) + "\n")
    with (HERE / "summary.csv").open("w") as f:
        writer = csv.DictWriter(f, fieldnames=list(summary_rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(summary_rows)
    flat = []
    for r in results:
        flat.append({"case": r["case"], "round": r["round"], "operation": r["operation"],
            "rows": r["rows"], "max_length": r["max_length"], "ranges": r["range_count"],
            "range_max_over_target": r["range_max_over_target"],
            "original_makespan": r["original"]["proxy_makespan"],
            "weighted_makespan": r["weighted"]["proxy_makespan"],
            "original_efficiency": r["original"]["proxy_efficiency"],
            "weighted_efficiency": r["weighted"]["proxy_efficiency"],
            "ratio": r["modeled_makespan_ratio_original_over_weighted"]})
    with (HERE / "rounds.csv").open("w") as f:
        writer = csv.DictWriter(f, fieldnames=list(flat[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(flat)
    paths = [INPUT / "active-components.csv", INPUT / "summary.json", Path(__file__).resolve()]
    (HERE / "inputs.json").write_text(json.dumps([
        {"path": str(path), "bytes": path.stat().st_size,
         "sha256": hashlib.sha256(path.read_bytes()).hexdigest()} for path in paths], indent=2) + "\n")
    print(json.dumps(summary_rows, indent=2))


if __name__ == "__main__":
    main()
