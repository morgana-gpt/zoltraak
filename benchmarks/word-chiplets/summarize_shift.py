#!/usr/bin/env python3
"""Summarize verified, paired complete WordProgram shift measurements."""
import argparse
import csv
import json
import statistics
from collections import defaultdict
from pathlib import Path


def stats(values):
    return {"min": min(values), "median": statistics.median(values), "max": max(values)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    report = json.loads(args.report.read_text())
    samples = [row for row in report["samples"] if row["phase"] == "measured"]
    if not samples or not all(row["accepted"] for row in report["samples"]):
        raise ValueError("missing measurements or a rejected proof")
    groups = defaultdict(list)
    pairs = defaultdict(dict)
    for row in samples:
        groups[(row["direction"], row["count"], row["method"])].append(row)
        key = (row["direction"], row["count"], row["round"])
        if row["method"] in pairs[key]:
            raise ValueError(f"duplicate sample: {key} {row['method']}")
        pairs[key][row["method"]] = row
        profile = row["profile"]
        stages = sum(profile[name] for name in [
            "layout_compile_ms", "pack_ms", "matrix_and_secondary_tiling_ms",
            "commitment_and_ood_ms", "batching_and_transpose_ms", "sumcheck_and_pcs_opening_ms",
        ]) + sum(family["prove_ms"] for family in profile["families"])
        if abs(stages - row["accounted_stage_ms"]) > 0.001:
            raise ValueError("stage accounting does not reproduce")
        if abs(stages + row["other_ms"] - row["prove_ms"]) > 0.02:
            raise ValueError("outer proving time does not reproduce")
        if profile["total_ms"] > row["prove_ms"] + 0.01:
            raise ValueError("profile total exceeds outer time")
    for key, pair in pairs.items():
        if set(pair) != {"boolean", "mask_hybrid"}:
            raise ValueError(f"incomplete pair: {key}")
        if pair["boolean"]["semantic_checksum_noncryptographic"] != pair["mask_hybrid"]["semantic_checksum_noncryptographic"]:
            raise ValueError(f"unmatched inputs: {key}")
    rows = []
    for (direction, count, method), values in sorted(groups.items()):
        if len(values) != report["repeats"]:
            raise ValueError("incomplete repeated case")
        for name in ["primary_bytes", "live_image_bytes", "padded_image_bytes"]:
            if len({row[name] for row in values}) != 1:
                raise ValueError(f"public shape changed: {name}")
        summary = {"direction": direction, "count": count, "method": method, "repeats": len(values)}
        for name in ["prove_ms", "verify_ms", "proof_bytes", "program_prepare_ms", "frame_generation_ms",
                     "semantic_generation_ms", "family_total_ms", "other_ms", "return_and_drop_tail_ms",
                     "profile_unaccounted_ms"]:
            summary[name] = stats([row[name] for row in values])
        for name in ["primary_bytes", "live_image_bytes", "padded_image_bytes", "commitment_shape"]:
            summary[name] = values[0][name]
        summary["profile_stages_ms"] = {
            name: stats([row["profile"][name] for row in values])
            for name in ["layout_compile_ms", "pack_ms", "matrix_and_secondary_tiling_ms",
                         "commitment_and_ood_ms", "batching_and_transpose_ms", "sumcheck_and_pcs_opening_ms", "total_ms"]
        }
        families = {family["chiplet"] for row in values for family in row["profile"]["families"]}
        summary["families_ms"] = {
            str(family): stats([sum(f["prove_ms"] for f in row["profile"]["families"] if f["chiplet"] == family) for row in values])
            for family in sorted(families)
        }
        rows.append(summary)
    comparisons = []
    for direction, count in sorted({(key[0], key[1]) for key in pairs}):
        ratios = [pair["boolean"]["prove_ms"] / pair["mask_hybrid"]["prove_ms"]
                  for key, pair in pairs.items() if key[:2] == (direction, count)]
        comparisons.append({"direction": direction, "count": count,
                            "paired_boolean_over_hybrid_prove_ratio": stats(ratios),
                            "interpretation": "ratio above 1 means the hybrid took less wall time"})
    summary = {"scope": report["scope"], "allocator": report["allocator"],
               "backend_workers": report["backend_workers"], "rayon_workers": report["rayon_workers"],
               "driver_commit": report["benchmark_driver_commit"], "runtime_commit": report["runtime_library_commit"],
               "verified_measured_proofs": len(samples), "controls": report["controls"],
               "statistics": "minimum, median, maximum of repeats; warmups and controls excluded",
               "cases": rows, "comparisons": comparisons}
    out = args.report.parent
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    with (out / "summary.csv").open("w", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["direction", "count", "method", "repeats", "prove_median_ms", "prove_min_ms", "prove_max_ms",
                         "verify_median_ms", "proof_median_bytes", "primary_bytes", "live_image_bytes", "padded_image_bytes",
                         "layout_ms", "pack_ms", "matrix_and_tiling_ms", "commitment_ms", "families_ms", "adjoint_ms",
                         "sumcheck_and_pcs_ms", "other_ms", "return_drop_tail_ms"])
        for row in rows:
            stage = row["profile_stages_ms"]
            writer.writerow([row["direction"], row["count"], row["method"], row["repeats"],
                             row["prove_ms"]["median"], row["prove_ms"]["min"], row["prove_ms"]["max"],
                             row["verify_ms"]["median"], row["proof_bytes"]["median"], row["primary_bytes"],
                             row["live_image_bytes"], row["padded_image_bytes"],
                             *[stage[name]["median"] for name in ["layout_compile_ms", "pack_ms", "matrix_and_secondary_tiling_ms", "commitment_and_ood_ms"]],
                             row["family_total_ms"]["median"], stage["batching_and_transpose_ms"]["median"],
                             stage["sumcheck_and_pcs_opening_ms"]["median"], row["other_ms"]["median"], row["return_and_drop_tail_ms"]["median"]])
    print(json.dumps({"summary": str(out / "summary.json"), "verified_measured_proofs": len(samples)}))


if __name__ == "__main__":
    main()
