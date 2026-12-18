#!/usr/bin/env python3
"""Extract current connected-EVM samples without combining independent medians."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import statistics


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def stats(values):
    return {"median":statistics.median(values), "min":min(values), "max":max(values), "samples":values}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("run", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    manifest = json.loads((args.run/"manifest.json").read_text())
    ranges, phases, components, workloads = [], [], [], []
    summary = {"runtime_source_commit":manifest["runtime_source_commit"], "conditions":[],
               "sampled_complete_proofs":0, "plain_profiled_identical_proofs":0,
               "generated_false_proofs":0, "rejected_before_proof":0, "trailing_rejections":0}
    for condition in manifest["results"]:
        source = Path(condition["report"])
        assert sha(source) == condition["sha256"]
        report = json.loads(source.read_text())
        iterations = report["iterations"]
        assert report["source_count"] == 374 and report["declared_zero_visit_be_sources"]
        measured = report["rounds"][1:]
        geometry = measured[0]["samples"][0]["profile"]
        workload = {"iterations":iterations, "gas":measured[0]["gas_used"],
                    "opcode_visits":measured[0]["opcode_visits"],
                    "primary_words":geometry["primary_words"], "primary_tiles":report["primary_tiles"],
                    "live_images":geometry["live_image_words"], "padded_images":geometry["padded_image_words"],
                    "live_sources":sum(item["visits"] != 0 for item in report["component_inventory"]),
                    "witness_generation_ms":stats([item["witness_generation_ms"] for item in measured]),
                    "process_usage":condition["process_usage"], "modes":[]}
        workloads.append({**{key:workload[key] for key in ["iterations","gas","opcode_visits","primary_words",
                          "primary_tiles","live_images","padded_images","live_sources"]},
                          "witness_generation_median_ms":workload["witness_generation_ms"]["median"],
                          "peak_rss_kib":condition["process_usage"]["max_rss_kib"]})
        for item in report["component_inventory"]:
            components.append({"iterations":iterations,"name":item["name"],"visits":item["visits"],
                               "primary_words_per_visit":item["primary_words_per_visit"],
                               "primary_words":item["primary_words"],
                               "chiplets_per_visit":json.dumps(item["chiplets_per_visit"],separators=(",",":"))})
        for mode in report["modes"]:
            samples = [sample for round in measured for sample in round["samples"] if sample["mode"] == mode]
            assert sorted(sample["position"] for sample in samples) == [0,1,2,3]
            result = {"mode":mode, "prove_ms":stats([sample["prove_ms"] for sample in samples]),
                      "verify_ms":stats([sample["verify_ms"] for sample in samples]),
                      "key_prepare_ms":stats([sample["key_prepare_ms"] for sample in samples]),
                      "cleanup_wrapper_ms":stats([sample["prove_ms"]-sample["profile"]["total_ms"] for sample in samples])}
            workload["modes"].append(result)
            for metric in ["prove_ms","verify_ms","key_prepare_ms","cleanup_wrapper_ms"]:
                ranges.append({"iterations":iterations,"mode":mode,"metric":metric,
                               **{key:result[metric][key] for key in ["median","min","max"]}})
            for field in ["layout_compile_ms","pack_ms","matrix_and_secondary_tiling_ms", "commitment_and_ood_ms",
                          "permutation_preparation_ms","permutation_argument_ms","batching_and_transpose_ms",
                          "sumcheck_and_pcs_opening_ms","total_ms"]:
                values = [sample["profile"][field] for sample in samples]
                phases.append({"iterations":iterations,"mode":mode,"phase":field,
                               **{key:stats(values)[key] for key in ["median","min","max"]}})
            local = [sum(family["prove_ms"] for family in sample["profile"]["families"]) for sample in samples]
            phases.append({"iterations":iterations,"mode":mode,"phase":"local_families_sum_ms",
                           **{key:stats(local)[key] for key in ["median","min","max"]}})
        assert len(report["negative_controls"]) == 12
        for item in report["negative_controls"]:
            assert item.get("rejected") or item.get("rejected_before_proof")
            summary["generated_false_proofs" if item["generated_false_proof"] else "rejected_before_proof"] += 1
        summary["sampled_complete_proofs"] += 20
        summary["plain_profiled_identical_proofs"] += len(report["diagnostics"])
        summary["trailing_rejections"] += 20
        summary["conditions"].append(workload)
        (args.output/f"report-{iterations}.json").write_bytes(source.read_bytes())
    for name, rows in [("ranges.csv",ranges),("word-phases.csv",phases),("component-visits.csv",components),
                       ("workloads.csv",workloads)]:
        with (args.output/name).open("w") as file:
            writer = csv.DictWriter(file,fieldnames=list(rows[0]));writer.writeheader();writer.writerows(rows)
    (args.output/"manifest.json").write_bytes((args.run/"manifest.json").read_bytes())
    (args.output/"summary.json").write_text(json.dumps(summary,indent=2)+"\n")
    print(json.dumps(summary,indent=2))


if __name__ == "__main__":
    main()
