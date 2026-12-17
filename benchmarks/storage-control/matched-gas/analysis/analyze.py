#!/usr/bin/env python3
"""Read-only shape analysis; no matrix, key, witness or proof generation."""
import csv
import hashlib
import json
import math
from pathlib import Path
import statistics

HERE = Path(__file__).resolve().parent
MEASURED = HERE.parent / "storage-matched-gas-measured"
REPORT = json.loads((MEASURED / "report.json").read_text())
CATALOGUE = json.loads((HERE / "catalogue.json").read_text())["components"]


def ceildiv(n, k):
    return (n + k - 1) // k


def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def save_csv(name, rows):
    with (HERE / name).open("w") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)


summaries, round_rows, all_components, row_histograms = [], [], [], []
for validation in REPORT["validation"]:
    label = validation["label"]
    statement = json.loads((MEASURED / f"{label}-statement.json").read_text())
    header = json.loads((MEASURED / f"{label}-header.json").read_text())
    counts = statement["counts"]
    assert len(counts) == len(CATALOGUE) == 998
    active = [(c, n) for c, n in zip(CATALOGUE, counts) if n]
    bit = [(c, max(c["bit_channel_widths"]), n) for c, n in active
           if max(c["bit_channel_widths"])]
    bus = [(c, ceildiv(c["send_slots"], 2) + ceildiv(c["receive_slots"], 2), n)
           for c, n in active]
    static = sum(width for _, width, _ in bit)
    weighted = sum(width * n for _, width, n in bit)
    assert weighted == validation["total_boolean_rows"]
    assert sum(c["boolean_terms"] * n for c, n in active) == validation["total_boolean_terms"]
    assert sum(n for c, n in active if c["id"] < 985) == validation["total_source_visits"]
    assert sum((c["send_port_words"] + c["receive_port_words"]) * n
               for c, n in active if c["id"] < 985) == validation["total_source_port_words"]
    assert sum(n for c, n in active if c["kind"] == "keccak") == validation["total_keccak_permutations"]

    tiles_by_component = {}
    for tile in header["tiles"]:
        tiles_by_component[tile["component"]] = tiles_by_component.get(tile["component"], 0) + 1
    for c, n in active:
        row = {"case": label, "id": c["id"], "name": c["name"], "kind": c["kind"],
               "visits": n, "boolean_rows": c["boolean_rows"],
               "bit_channel_width": max(c["bit_channel_widths"]),
               "native_channel_width": max(c["native_channel_widths"]),
               "boolean_terms": c["boolean_terms"],
               "weighted_boolean_rows": c["boolean_rows"] * n,
               "weighted_boolean_terms": c["boolean_terms"] * n,
               "send_slots": c["send_slots"], "receive_slots": c["receive_slots"],
               "weighted_bus_slots": (c["send_slots"] + c["receive_slots"]) * n,
               "weighted_bus_pairs": (ceildiv(c["send_slots"], 2) + ceildiv(c["receive_slots"], 2)) * n,
               "source_port_words_per_visit": c["send_port_words"] + c["receive_port_words"],
               "weighted_port_words": (c["send_port_words"] + c["receive_port_words"]) * n,
               "witness_words": c["witness_words"], "tiles": tiles_by_component.get(c["id"], 0),
               "materialized_row_length_after_3": ceildiv(n, 8),
               "abc_bytes_per_row_after_3": 48 * ceildiv(n, 8)}
        all_components.append(row)

    for axis, rows in [("boolean", bit), ("bus", bus)]:
        for round_index in range(header["instance_bits"]):
            lengths = [(width, ceildiv(n, 1 << round_index)) for _, width, n in rows]
            round_rows.append({"case": label, "axis": axis, "round": round_index,
                "representation": "packed_boolean" if axis == "boolean" and round_index < 3 else "dense_abc",
                "static_rows": sum(w for w, _ in lengths),
                "live_entries": sum(w * length for w, length in lengths),
                "message_entries_even_padded": sum(w * (2 * ceildiv(length, 2)) for w, length in lengths),
                "adjacent_pairs": sum(w * ceildiv(length, 2) for w, length in lengths),
                "odd_nontrivial_rows": sum(w for w, length in lengths if length > 1 and length % 2),
                "singleton_rows": sum(w for w, length in lengths if length == 1),
                "largest_row_length": max((length for _, length in lengths), default=0),
                # Diagnostic only: ordinary Cubic does not use this SIMD-8 loop.
                "hypothetical_groups_of_8": sum(w * (length // 8) for w, length in lengths),
                "hypothetical_tail_entries_mod_8": sum(w * (length % 8) for w, length in lengths)})

    packed_slots = sum(sum(c["bit_channel_widths"]) * 64 * ceildiv(n, 64) for c, _, n in bit)
    packed_live = sum(sum(c["bit_channel_widths"]) * n for c, _, n in bit)
    materialized = sum(w * ceildiv(n, 8) for _, w, n in bit)
    child = next((c, w, n) for c, w, n in bit if c["id"] == 494)
    _, child_width, child_count = child
    child_len = ceildiv(child_count, 8)
    row_offset = sum(w for c, w, n in bit if c["id"] < 494)
    runs = [r for r in REPORT["runs"] if r["label"] == label and r["round"] != "warmup"]
    case_rounds = [r for r in round_rows if r["case"] == label and r["axis"] == "boolean"]
    by_length = {}
    for c, w, n in bit:
        key = (n, ceildiv(n, 8))
        by_length[key] = by_length.get(key, 0) + w
    for (n, length), nrows in sorted(by_length.items()):
        row_histograms.append({"case": label, "visits_per_component": n,
            "row_length_after_3": length, "static_rows": nrows,
            "weighted_boolean_rows": nrows * n,
            "materialized_abc_entries": nrows * length,
            "abc_bytes_per_row": length * 48,
            "abc_plus_even_message_bytes_per_row": length * 48 + ceildiv(length, 2) * 2 * 64})
    summary = {
        "label": label, "active_ids": len(active), "active_boolean_ids": len(bit),
        "active_static_boolean_rows": static, "weighted_boolean_rows": weighted,
        "mean_visits_per_static_boolean_row": weighted / static,
        "mean_visits_per_active_boolean_component": sum(n for c, w, n in bit) / len(bit),
        "max_component_visits": max(counts), "global_instance_bits": header["instance_bits"],
        "conceptual_global_instance_cube_occupancy": weighted / (static * (1 << header["instance_bits"])),
        "note_cube": "The implementation is ragged; this is not allocated padding.",
        "packed_64bit_occupancy": packed_live / packed_slots,
        "materialized_abc_entries_after_3": materialized,
        "materialized_abc_payload_bytes_after_3": materialized * 48,
        "materialized_8way_occupancy": weighted / (8 * materialized),
        "boolean_message_entries_all_instance_rounds": sum(r["message_entries_even_padded"] for r in case_rounds),
        "boolean_message_entries_dense_rounds_after_3": sum(r["message_entries_even_padded"] for r in case_rounds if r["round"] >= 3),
        "odd_nontrivial_rows_at_first_dense_bind": case_rounds[3]["odd_nontrivial_rows"],
        "bus_static_pair_rows": sum(w for _, w, n in bus),
        "bus_pair_instances": sum(w * n for _, w, n in bus),
        "total_bus_slot_instances": sum((c["send_slots"] + c["receive_slots"]) * n for c, n in active),
        "source_port_words": validation["total_source_port_words"],
        "source_visits": validation["total_source_visits"],
        "source_boolean_terms": validation["total_boolean_terms"],
        "global_keccak_visits": validation["total_keccak_permutations"],
        "tiles": len(header["tiles"]), "word_bits": header["word_bits"],
        "child_reference": {"id": 494, "static_rows": child_width, "visits": child_count,
            "weighted_row_fraction": child_width * child_count / weighted,
            "row_length_after_3": child_len, "abc_bytes_per_row": 48 * child_len,
            "abc_plus_even_message_bytes_per_row": 48 * child_len + 64 * (2 * ceildiv(child_len, 2)),
            "ordered_row_offset": row_offset,
            "guided_batch_approx_at_row_offset_24_workers": (static - row_offset) // (24 * 4),
            "note_batch": "Formula evaluated at region start, not an observed worker claim; concurrent observed-counter values vary."},
        "phases_ms": {phase: [r["phase_profile"][phase][1] for r in runs]
            for phase in ["Packed Boolean capture", "Packed Boolean materialization",
                "Tiled product preparation", "Tiled upper product tree", "Tiled common quadratic layer",
                "Tiled packed Keccak base with R1CS", "Tiled scatter and linear maps"]},
        "prove_ms": [r["prove_ms"] for r in runs],
        "aggregate_cpu_to_wall_ratio": [(r["rusage"]["user_ms"] + r["rusage"]["system_ms"]) / r["prove_ms"] for r in runs],
        "rusage": [r["rusage"] for r in runs],
        "top_boolean_components": sorted([r for r in all_components if r["case"] == label],
            key=lambda r: r["weighted_boolean_rows"], reverse=True)[:20]}
    summaries.append(summary)

audited = list(csv.DictReader((HERE.parent / "storage-matched-gas-independent-audit" / "cases.csv").open()))
for a, s, v in zip(audited, summaries, REPORT["validation"]):
    assert a["label"] == s["label"]
    assert int(a["boolean_rows_total"]) == s["weighted_boolean_rows"]
    assert int(a["source_visits_total"]) == s["source_visits"]
    assert int(a["source_port_words_total"]) == s["source_port_words"]

save_csv("active-components.csv", all_components)
save_csv("instance-rounds.csv", round_rows)
save_csv("row-lengths.csv", row_histograms)
(HERE / "summary.json").write_text(json.dumps(summaries, indent=2) + "\n")
paths = [MEASURED / "report.json", HERE / "catalogue.rs", HERE / "catalogue.json", HERE / "analyze.py"]
paths += [MEASURED / f"{v['label']}-{kind}.json" for v in REPORT["validation"] for kind in ["statement", "header"]]
(HERE / "inputs.json").write_text(json.dumps([
    {"path": str(p), "bytes": p.stat().st_size, "sha256": sha(p)} for p in paths], indent=2) + "\n")
print("All five cases reconcile exact compiled rows/terms, visits, Keccak and port words; independent audit totals agree.")
