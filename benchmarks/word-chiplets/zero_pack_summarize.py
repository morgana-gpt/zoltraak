#!/usr/bin/env python3
"""Separate untraced one-pack timings from traced shared-stage diagnostics."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import statistics


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def timing(samples, field):
    values = [sample[field] for sample in samples if not sample["warmup"]]
    assert len(values) == 4 and all(sample["unsubscribed"] for sample in samples)
    return dict(median_ms=statistics.median(values), minimum_ms=min(values), maximum_ms=max(values))


def span(diagnostic, name):
    value = diagnostic["spans"].get(name, [0, 0])
    return dict(calls=value[0], inclusive_ms=value[1], traced_diagnostic_only=True)


def write_csv(path, rows):
    with path.open("w", newline="") as file:
        writer = csv.DictWriter(file, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pilot", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((args.pilot / "manifest.json").read_text())
    local = json.loads((args.pilot / "result/local.json").read_text())
    full = json.loads((args.pilot / "result/full.json").read_text())
    local_rows, full_rows, stages = [], [], []
    for result in local["reports"]:
        diagnostic = result["diagnostic"]
        assert diagnostic["proof_byte_identical"] and diagnostic["traced_not_in_primary_medians"]
        wall = timing(result["samples"], "complete_local_reduction_ms")
        row = dict(rows=result["rows"], count=result["count"], pattern=result["pattern"],
                   nominal_row_packs=result["abc"]["allocated_row_packs"], kept_row_packs=result["abc"]["kept_row_packs"],
                   abc_bytes=result["abc"]["abc_bytes"], **wall,
                   preparation_ms=result["production_prepare_ms"], known_endpoint_median_ms=timing(result["samples"], "known_abc_endpoint_oracle_ms")["median_ms"])
        local_rows.append(row)
        stages.append(dict(scope="conditional_local", rows=row["rows"], count=row["count"], pattern=row["pattern"],
            measured_unsubscribed_wall=wall, traced_diagnostic_wall_ms=diagnostic["complete_local_reduction_ms"],
            traced_stages={name:span(diagnostic,name) for name in ["Isolated old RS64 message", "Isolated old RS64 field fold",
                "Isolated old cubic sumcheck", "Isolated old low normalization", "Isolated old original slice fold"]}))
    for result in full:
        diagnostic = result["diagnostic"]
        assert diagnostic["proof_byte_identical"] and diagnostic["traced_not_in_primary_medians"]
        assert all(result["controls"].values())
        geometry = result["samples"][1]["pcs_geometry"]
        assert all(sample["pcs_geometry"] == geometry for sample in result["samples"])
        row = dict(rows=result["rows_per_component"], components=result["components"], count=result["count"], pattern=result["pattern"],
                   nominal_row_packs=result["abc_allocated_row_packs"], kept_row_packs=result["abc_kept_row_packs"],
                   abc_bytes=result["abc_bytes"], **timing(result["samples"],"complete_prove_ms"),
                   compact_words=result["samples"][1]["compact_words"],
                   pcs_table_words=geometry["padded_table_words"], physically_written_lane_words=geometry["written_lane_words"],
                   words_per_lane=geometry["words_per_lane"], written_lanes=geometry["written_lanes"],
                   encoded_domain_log=geometry["encoded_domain_log"], source_description_bytes=result["source_description_bytes"],
                   key_description_bytes=result["key_description_bytes"], source_build_ms=result["source_build_ms"], key_build_ms=result["key_build_ms"],
                   witness_generation_ms=result["witness_generation_ms"], packing_median_ms=timing(result["samples"],"packing_ms")["median_ms"],
                   verify_median_ms=timing(result["samples"],"verify_ms")["median_ms"])
        full_rows.append(row)
        stages.append(dict(scope="full_prover", rows=row["rows"], components=row["components"], count=row["count"], pattern=row["pattern"],
            measured_unsubscribed_wall=timing(result["samples"],"complete_prove_ms"), traced_diagnostic_after_pack_ms=diagnostic["proof_after_pack_ms"],
            traced_stages={name:span(diagnostic,name) for name in ["Tiled scatter and linear maps", "Tiled commitment",
                "Tiled common quadratic layer", "RS64 message", "RS64 fold", "Common RS64 normalization",
                "Tiled universal contraction", "Initial tiling", "Tiled PCS opening"]}))
    slopes = []
    for count in [1,64]:
        for pattern in ["all_zero", "one_live_lane_63_zero", "affine_zero_witness"]:
            a,b=[next(row for row in local_rows if (row["rows"],row["count"],row["pattern"])==(rows,count,pattern)) for rows in [1024,4096]]
            slopes.append(dict(scope="conditional_local",count=count,pattern=pattern,from_rows=1024,to_rows=4096,
                denominator_additional_nominal_row_packs=3072,
                incremental_complete_local_us_per_nominal_row_pack=1000*(b["median_ms"]-a["median_ms"])/3072,
                caveat="Includes remaining local reduction and changed row-axis transcript rounds; not a forced retained-zero kernel or per-component intercept."))
    marginal = []
    for rows in [64,1024,4096]:
        for count in [1,64]:
            for pattern in ["all_zero","one_live_lane_63_zero"]:
                selected=sorted([row for row in full_rows if (row["rows"],row["count"],row["pattern"])==(rows,count,pattern)],key=lambda row:row["components"])
                for a,b in zip(selected,selected[1:]):
                    denominator=(b["components"]-a["components"])*rows
                    marginal.append(dict(rows=rows,count=count,pattern=pattern,from_components=a["components"],to_components=b["components"],
                        denominator_additional_nominal_row_packs=denominator,
                        complete_prover_increment_ms=b["median_ms"]-a["median_ms"],
                        complete_prover_increment_us_per_nominal_row_pack=1000*(b["median_ms"]-a["median_ms"])/denominator,
                        same_pcs_table_size=a["pcs_table_words"]==b["pcs_table_words"],
                        same_physical_written_lanes=a["written_lanes"]==b["written_lanes"],
                        caveat="Full proof includes shared transcript, bus, contraction and PCS. Four-sample pilot can be noisy; this is not a pure row-kernel slope."))
    files=[args.pilot/"manifest.json"]+list((args.pilot/"result").glob("*.json"))
    record=dict(source_commit=manifest["driver_source_commit"],runtime_source_commit=manifest["runtime_source_commit"],
                runtime_manifest_sha256=manifest["runtime_manifest_sha256"],pilot_directory=str(args.pilot.resolve()),
                primary_timing_subscriber="none",diagnostic_trace_proof_bytes_identical=True,
                warmups_per_cell=1,measured_samples_per_cell=4,native_workers=4,rayon_workers=4,address_space_cap_bytes=24<<30,
                artifact_hashes={str(path.relative_to(args.pilot)):{"bytes":path.stat().st_size,"sha256":digest(path)}for path in files},
                retained_proof_sha256={str(path.relative_to(args.pilot)):digest(path) for path in sorted((args.pilot/"result").glob("*.proof"))},
                affine_zero_controls=local["affine_zero_witness_controls"],local=local_rows,full=full_rows,
                local_slopes=slopes,full_marginal_costs=marginal,
                cautions=["Zero AND ABC rows are elided; no forced-retained-zero kernel was measured.",
                          "The complete standalone conditional-local transcript must not be multiplied by component count.",
                          "N=1 and N=64 with one live lane have identical Boolean ABC row-pack arrays but different source/commitment sizes.",
                          "Tracing diagnostics are separate from unsubscribed wall medians.",
                          "No catalogue extrapolation or payload-throughput claim is made."])
    write_csv(output/"local.csv",local_rows)
    write_csv(output/"full.csv",full_rows)
    (output/"stages.json").write_text(json.dumps(stages,indent=2)+"\n")
    (output/"summary.json").write_text(json.dumps(record,indent=2)+"\n")
    print(json.dumps({"local_cells":len(local_rows),"full_cells":len(full_rows),"output":str(output)}))


if __name__ == "__main__":
    main()
