"""Recompute per-block rates and disjoint phase shares from prove_cost timings.

Run with one or more unmodified prove_cost CSV files for a single configuration,
or with the combined trials CSV from the benchmark report. Each file must cover
the same mainnet blocks in each pass. Match blocks by height, not argument order.
"""

import argparse
import csv
import statistics
import sys
from collections import defaultdict
from decimal import Decimal
from pathlib import Path


PHASES = ("Keccak", "BitZ", "Boolean R1CS", "Grand product", "Field R1CS", "Rest")


def intervals(row):
    """Return elapsed, prover and five disjoint IOP durations in nanoseconds."""
    def ns(key):
        value = Decimal(row[key]) * 1_000_000
        if not value.is_finite() or value < 0 or value != int(value):
            raise ValueError(f"invalid millisecond interval for {key}")
        return int(value)

    elapsed = ns("Block to proof")
    prover = ns("Block prover")
    base = ns("Tiled packed Keccak base with R1CS") - ns("Common rounds inside Keccak base")
    # Callbacks can advance multiple common rounds. Deduct the whole callback,
    # including its shared transcript work, before adding the independent prefix.
    direct = (
        ns("Tiled paired Keccak rounds 11 through 1") + base,
        ns("Mul256 to binary"),
        ns("Common Boolean preparation") + ns("Common component RS64 projection")
        + ns("Common Boolean rounds") + ns("Common RS64 component normalization"),
        ns("Tiled product preparation") + ns("Common product rounds"),
        ns("Common field setup") + ns("Common field rounds"),
    )
    if base < 0 or not 0 < prover <= elapsed or sum(direct) > prover:
        raise ValueError("inconsistent inclusive timings")
    return elapsed, prover, *direct


def measured(files):
    """Group measured calls by configuration and height, checking each pass."""
    groups = defaultdict(lambda: defaultdict(list))
    workload = {}
    for file in files:
        passes = defaultdict(dict)
        with file.open(newline="") as stream:
            for row in csv.DictReader(stream):
                config = (row.get("physical_cores", ""), row.get("witness_workers", ""))
                trial = int(row["trial"])
                block = int(row["block_number"])
                gas = int(row["gas_used"])
                if trial < 0 or gas < 0:
                    raise ValueError(f"invalid trial or gas for block {block}")
                batch = passes[config, row.get("run"), trial]
                if block in batch:
                    raise ValueError(f"duplicate block {block} in one pass")
                batch[block] = gas
                if trial:
                    groups[config][block].append(intervals(row))
        if not passes:
            raise ValueError(f"no measured calls in {file}")
        trials = defaultdict(set)
        for config, run, trial in passes:
            trials[config, run].add(trial)
        for numbers in trials.values():
            if min(numbers) != 0 or len(numbers) < 2 or max(numbers) != len(numbers) - 1:
                raise ValueError(f"expected warm-up and consecutive measured trials in {file}")
        for batch in passes.values():
            if not workload:
                workload = batch
            if workload != batch:
                raise ValueError(f"block list or gas changed in {file}")
    return workload, groups


def summaries(workload, groups, phases):
    for (cores, workers), blocks in groups.items():
        counts = {len(rows) for rows in blocks.values()}
        if len(counts) != 1 or blocks.keys() != workload.keys():
            raise ValueError("different sample counts across blocks")
        passes = counts.pop()
        calls = [call for rows in blocks.values() for call in rows]
        elapsed, prover, *direct = map(sum, zip(*calls, strict=True))
        config = dict(physical_cores=cores, witness_workers=workers)
        if phases:
            for name, duration in zip(PHASES, direct + [elapsed - sum(direct)], strict=True):
                proving = duration if name != "Rest" else prover - sum(direct)
                yield dict(**config, phase=name, seconds_per_pass=duration / passes / 1e9,
                           mean_ms_per_block=duration / len(calls) / 1e6,
                           pct_witness_and_proof=duration * 100 / elapsed,
                           prover_seconds_per_pass=proving / passes / 1e9,
                           pct_prover=proving * 100 / prover)
            continue
        # With nanoseconds in the denominator, gas * 1000 gives MGas/s.
        rates = {height: workload[height] * 1000 * passes / sum(t[0] for t in rows)
                 for height, rows in blocks.items()}
        slow = min(rates, key=rates.get)
        fast = max(rates, key=rates.get)
        gas = sum(workload.values()) * passes
        yield dict(**config, blocks=len(blocks), gas_per_pass=sum(workload.values()),
                   measured_passes=passes, measured_proofs=len(calls),
                   sustained_mgas_per_s=gas * 1000 / elapsed,
                   prover_ns_per_gas=prover / gas if gas else None,
                   witness_proof_ns_per_gas=elapsed / gas if gas else None,
                   average_mgas_per_s=statistics.fmean(rates.values()),
                   median_mgas_per_s=statistics.median(rates.values()),
                   worst_mgas_per_s=rates[slow], worst_block=slow, worst_gas=workload[slow],
                   best_mgas_per_s=rates[fast], best_block=fast, best_gas=workload[fast])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", type=Path, nargs="+")
    parser.add_argument("--phases", action="store_true", help="emit phase shares instead of rates")
    args = parser.parse_args()
    rows = list(summaries(*measured(args.files), args.phases))
    writer = csv.DictWriter(sys.stdout, list(rows[0]), lineterminator="\n")
    writer.writeheader()
    for row in rows:
        writer.writerow({key: f"{v:.8f}" if isinstance(v, float) else v for key, v in row.items()})


if __name__ == "__main__":
    main()
