#!/usr/bin/env python3
"""Report-only classification of the documented no-authored-caller population."""
import hashlib
import json
from pathlib import Path
import sys


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def main():
    rows_path, catalogue_path, output = map(Path, sys.argv[1:])
    assert digest(rows_path) == "763421d47716c80143c6d7cd867376d971f95feb0f707adefcd3184e8730f04d"
    assert digest(catalogue_path) == "9f706f85cdbbb9281ca1eb1ab7007d1d9725451318582121b86308572e117bb5"
    report = json.loads(rows_path.read_text())
    sources = json.loads(catalogue_path.read_text())
    records = report["records"]
    assert len(records) == len(sources) == 415
    for index, (record, source) in enumerate(zip(records, sources)):
        assert record["index_in_input_catalogue"] == index
        assert record["name"] == source["name"]
    by_name = {r["name"]: r for r in records}
    assert len(by_name) == len(records)
    copy_names = {
        f"copy_{family}_source_words_{s}_target_words_{t}"
        for family in ("tail", "fragment") for s in range(4) for t in range(4)
    }
    documented = copy_names | {"frame_gas_admit", "keccak_f1600"}
    calls = {call["callee"] for source in sources for call in source["calls"]}
    for name in documented:
        assert name in by_name
        source = sources[by_name[name]["index_in_input_catalogue"]]
        assert source["callable"] is not None
        assert source["callable"]["name"] not in calls

    def group(names, itemize=False):
        selected = [r for r in records if r["name"] in names]
        ordinary = [r for r in selected if r["status"] == "ordinary_stock_relation"]
        unsupported = [r["name"] for r in selected if r not in ordinary]
        value = {
            "catalogue_bodies": len(selected), "ordinary_bodies": len(ordinary),
            "unsupported_names": unsupported,
            "ordinary_ragged_boolean_row_subtotal": sum(r["boolean"]["actual_rows"] for r in ordinary),
            "ordinary_syntactic_nonlinear_boolean_row_subtotal": sum(r["boolean"]["syntactic_nonlinear_rows"] for r in ordinary),
            "ordinary_other_boolean_row_subtotal": sum(r["boolean"]["other_rows"] for r in ordinary),
            "ordinary_native_field_row_subtotal": sum(r["native_field_rows"] for r in ordinary),
            "ordinary_boolean_affine_term_subtotal": sum(r["boolean"]["affine_terms"] for r in ordinary),
            "ordinary_logical_power_of_two_subtotal": sum(r["boolean"]["per_component_power_of_two_reference"] for r in ordinary),
        }
        if itemize:
            value["itemized"] = [{"name": r["name"], "boolean_rows": r.get("boolean", {}).get("actual_rows"),
                                  "native_field_rows": r.get("native_field_rows"), "status": r["status"]} for r in selected]
        return value

    value = {
        "scope": "report-only exact-name classification; no re-lowering, generation, proof or timing",
        "classification_reference": "https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/IRs/Experimental-word-DSL-migration.md#L49",
        "rows_sha256": digest(rows_path), "catalogue_sha256": digest(catalogue_path),
        "documented_34_no_authored_caller_bodies": group(documented, itemize=True),
        "ordinary_frame_gas_admit": group({"frame_gas_admit"}),
        "ordinary_32_standalone_copy_bodies": group(copy_names),
        "remaining_ordinary_population_without_reachability_classification": group({r["name"] for r in records if r["status"] == "ordinary_stock_relation"} - documented),
        "not_a_general_reachability_proof": True,
        "resource_driven_bodies_not_classified_by_call_indegree": True,
        "public_standalone_helper_calls_remain_possible": True,
    }
    output.write_text(json.dumps(value, indent=2) + "\n")
    print(json.dumps({k: {a: b for a, b in v.items() if a != "itemized"} if isinstance(v, dict) else v for k, v in value.items()}, indent=2))


if __name__ == "__main__":
    main()
