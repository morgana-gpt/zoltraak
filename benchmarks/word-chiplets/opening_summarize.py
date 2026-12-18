#!/usr/bin/env python3
"""Summarize accepted full mock proofs and their final-opening phase times."""
import argparse
import csv
import json
import statistics
from pathlib import Path


def stats(values):
    return {"min": min(values), "median": statistics.median(values), "max": max(values)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    report = json.loads(args.report.read_text())
    samples = report["samples"]
    if not all(sample["accepted"] for sample in samples):
        raise ValueError("a full proof was rejected")
    cases = []
    for fixture in sorted({sample["fixture"] for sample in samples}):
        rows = [sample for sample in samples if sample["fixture"] == fixture and sample["phase"] == "measured"]
        if len(rows) != report["rounds"]:
            raise ValueError("incomplete repeated fixture")
        row = {"fixture": fixture, "repeats": len(rows), "primary_words": rows[0]["primary_words"],
               "family_totals": rows[0]["family_totals"]}
        for key in ["prove_ms", "verify_ms", "proof_bytes", "generation_ms"]:
            row[key] = stats([sample[key] for sample in rows])
        row["opening_group_ms"] = stats([sample["profile"]["sumcheck_and_pcs_opening_ms"] for sample in rows])
        first = rows[0]["profile"].get("opening")
        if first is not None:
            shape = {key: value for key, value in first.items() if not key.endswith("_ms")}
            row["opening_shape"] = shape
            for sample in rows:
                inner = sample["profile"]["opening"]
                if {key: value for key, value in inner.items() if not key.endswith("_ms")} != shape:
                    raise ValueError("opening shape changed between rounds")
                accounted = sum(inner[key] for key in ["table_preparation_ms", "product_sumcheck_ms", "claim_preparation_ms", "pcs_opening_ms", "cleanup_ms"])
                if accounted > inner["total_ms"] + 0.02:
                    raise ValueError("phase timers overlap")
            row["opening_ms"] = {key: stats([sample["profile"]["opening"][key] for sample in rows])
                                 for key in first if key.endswith("_ms")}
        cases.append(row)
    result = {"scope": report["scope"], "allocator": report["allocator"], "backend_workers": report["backend_workers"],
              "rayon_workers": report["rayon_workers"], "driver_commit": report["driver_commit"], "runtime_commit": report["runtime_commit"],
              "statistics": "minimum, median and maximum; warmups and separate trace diagnostics excluded",
              "accepted_measured_proofs": sum(sample["phase"] == "measured" for sample in samples), "cases": cases}
    out = args.report.parent
    (out / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
    with (out / "summary.csv").open("w", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["fixture", "primary_words", "prove_median_ms", "prove_min_ms", "prove_max_ms", "opening_group_ms",
                         "tables_ms", "product_sumcheck_ms", "claim_preparation_ms", "pcs_ms", "cleanup_ms", "table_capacity_bytes"])
        for row in cases:
            phases = row.get("opening_ms", {})
            writer.writerow([row["fixture"], row["primary_words"], row["prove_ms"]["median"], row["prove_ms"]["min"], row["prove_ms"]["max"],
                             row["opening_group_ms"]["median"], *[phases.get(key, {}).get("median", "") for key in
                             ["table_preparation_ms", "product_sumcheck_ms", "claim_preparation_ms", "pcs_opening_ms", "cleanup_ms"]],
                             row.get("opening_shape", {}).get("sumcheck_table_capacity_bytes", "")])
    print(json.dumps({"summary": str(out / "summary.json"), "cases": len(cases)}))


if __name__ == "__main__":
    main()
