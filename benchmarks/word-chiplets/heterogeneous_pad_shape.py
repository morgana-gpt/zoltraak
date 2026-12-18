#!/usr/bin/env python3
"""Pin the reviewed cold-once Boolean row shape; no EVM semantics or timing."""
import argparse
import csv
import hashlib
import io
import json
from pathlib import Path
import subprocess

PINNED = "c67c0abe40026a778d02544411d13f06281e5b55"
CSV = "benchmarks/word-chiplets/cold-row-inventory-415.csv"
SHA = "cbe6a5b092c6682697781136f1804408a125185153930311c44079f8644fa8ba"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    raw = subprocess.check_output(["git", "show", f"{PINNED}:{CSV}"], cwd=root)
    assert hashlib.sha256(raw).hexdigest() == SHA
    records = list(csv.DictReader(io.StringIO(raw.decode())))
    assert len(records) == 415
    no_caller = {"frame_gas_admit"} | {
        f"copy_{family}_source_words_{source}_target_words_{target}"
        for family in ("tail", "fragment") for source in range(4) for target in range(4)
    }
    ordinary = [record for record in records if record["status"] == "ordinary_stock_relation"]
    omitted = [record for record in ordinary if record["name"] in no_caller]
    population = [record for record in ordinary if record["name"] not in no_caller]
    zeros = [record["name"] for record in population if int(record["actual_ragged_boolean_rows"]) == 0]
    bodies = [dict(inventory_index=int(record["index_in_input_catalogue"]), original_name=record["name"],
                   synthetic_relation="independent_AND_bit_rows", boolean_rows=int(record["actual_ragged_boolean_rows"]),
                   input_groups=(int(record["actual_ragged_boolean_rows"]) + 63) // 64)
              for record in population if int(record["actual_ragged_boolean_rows"]) > 0]
    assert len(ordinary) == 397 and len(omitted) == 33 and len(population) == 364
    assert len(zeros) == 12 and len(bodies) == 352
    assert sum(body["boolean_rows"] for body in bodies) == 655888
    unsupported = [record["name"] for record in records if record["status"] != "ordinary_stock_relation"]
    assert len(unsupported) == 18
    active = {body["inventory_index"]: body for body in bodies}
    slots = []
    for record in records:
        index = int(record["index_in_input_catalogue"])
        assert index == len(slots)
        reason = ("active_synthetic_AND" if index in active else
                  "distinguished_adapter_excluded" if record["status"] != "ordinary_stock_relation" else
                  "documented_no_caller_helper" if record["name"] in no_caller else "zero_Boolean_rows")
        slots.append(dict(index=index, original_name=record["name"], disposition=reason,
                          synthetic_rows=active[index]["boolean_rows"] if index in active else 0,
                          visits=1 if index in active else 0))
    assert len(slots) == 415 and sum(slot["visits"] for slot in slots) == 352
    active_index_digest = hashlib.sha256("".join(f"{body['inventory_index']}\n" for body in bodies).encode()).hexdigest()
    geometry_digest = hashlib.sha256("".join(f"{body['inventory_index']},{body['boolean_rows']},{body['input_groups']}\n" for body in bodies).encode()).hexdigest()
    assert active_index_digest == "f2ff3f7c1d92fbbc4b5664abe4bbc64c9afcde8578a8bdd60e4760ac40907d6d"
    assert geometry_digest == "a9341345eb54332f1ba8c67e77be0d03cd1b005f3ef5f063ea0fe978429efa4f"
    result = dict(scope="Synthetic valid AND relations preserving the reviewed per-source Boolean row counts, not actual EVM semantics or a payload prediction",
                  inventory_commit=PINNED, inventory_path=CSV, inventory_csv_sha256=SHA,
                  active_index_ascii_lines_sha256=active_index_digest,
                  index_rows_groups_csv_lines_sha256=geometry_digest,
                  ordinary_population_before_zero_omission=364, catalogue_slots=slots, entry_slot=415, retained_bodies=bodies, zero_boolean_bodies_omitted=zeros,
                  documented_no_caller_ordinary_bodies_excluded=[record["name"] for record in omitted],
                  distinguished_sources_excluded=unsupported, actual_ragged_boolean_rows=655888,
                  population_native_field_rows_not_modeled=sum(int(record["native_field_rows"]) for record in population),
                  active_positive_body_native_field_rows_not_modeled=sum(int(record["native_field_rows"]) for record in population
                                                                        if int(record["actual_ragged_boolean_rows"]) > 0),
                  real_boolean_affine_terms_not_reproduced=sum(int(record["boolean_affine_terms"]) for record in population),
                  synthetic_boolean_affine_terms=3*655888,
                  synthetic_input_groups=sum(body["input_groups"] for body in bodies),
                  source_indices_preserved_with_empty_unvisited_placeholders=True,
                  index_scope="Input catalogue indices only; not the complete stock-wrapper/adapter layout",
                  source_indices_are_provenance_not_opcode_implementations=True)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"retained_bodies":len(bodies),"zero_bodies_omitted":len(zeros),"rows":655888}))


if __name__ == "__main__":
    main()
