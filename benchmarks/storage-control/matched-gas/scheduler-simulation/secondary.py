#!/usr/bin/env python3
"""Small bus-row control and long-row region diagnostics for the same model."""
import csv
import json
from pathlib import Path
from simulate import HERE, INPUT, WORKERS, ceildiv, guided_queue, weighted_ranges

rows = list(csv.DictReader((INPUT / "active-components.csv").open()))
cases = json.loads((INPUT / "summary.json").read_text())
bus_rows, regions = [], []
for case in cases:
    label = case["label"]
    components = sorted((row for row in rows if row["case"] == label), key=lambda row: int(row["id"]))
    for side in ["send", "receive"]:
        for depth in range(case["global_instance_bits"]):
            lengths = [max(1, ceildiv(int(row["visits"]), 1 << depth))
                       for row in components for _ in range(ceildiv(int(row[f"{side}_slots"]), 2))]
            ranges = weighted_ranges(lengths, WORKERS)
            costs = [2 * ceildiv(length, 2) for length in lengths]
            original = guided_queue(costs, WORKERS)
            weighted = guided_queue([sum(costs[a:b]) for a, b in ranges], WORKERS)
            bus_rows.append({"case": label, "side": side, "round": depth,
                "rows": len(lengths), "ranges": len(ranges),
                "original_makespan": original["proxy_makespan"],
                "weighted_makespan": weighted["proxy_makespan"],
                "ratio": original["proxy_makespan"] / weighted["proxy_makespan"],
                "original_efficiency": original["proxy_efficiency"],
                "weighted_efficiency": weighted["proxy_efficiency"]})
    for depth in [0, 3]:
        bit_components = [row for row in components if int(row["bit_channel_width"])]
        lengths = [ceildiv(int(row["visits"]), 1 << depth)
                   for row in bit_components for _ in range(int(row["bit_channel_width"]))]
        first = sum(int(row["bit_channel_width"]) for row in bit_components if int(row["id"]) < 494)
        last = first + 737
        old_ranges, counter = [], 0
        while counter < len(lengths):
            batch = max(1, min(4096, (len(lengths) - counter) // (WORKERS * 4)))
            end = min(len(lengths), counter + batch)
            old_ranges.append((counter, end))
            counter = end
        new_ranges = weighted_ranges(lengths, WORKERS)
        count = lambda ranges: sum(a < last and b > first for a, b in ranges)
        regions.append({"case": label, "round": depth, "region_first_row": first,
            "region_last_row_exclusive": last, "region_rows": 737,
            "old_claims_touching_region_in_fresh_counter_model": count(old_ranges),
            "new_ranges_touching_region": count(new_ranges)})

for name, data in [("bus-rounds.csv", bus_rows), ("heavy-region.csv", regions)]:
    with (HERE / name).open("w") as f:
        writer = csv.DictWriter(f, fieldnames=list(data[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)
summary = []
for case in cases:
    for side in ["send", "receive"]:
        rs = [row for row in bus_rows if row["case"] == case["label"] and row["side"] == side]
        summary.append({"case": case["label"], "side": side,
            "summed_ratio": sum(r["original_makespan"] for r in rs) / sum(r["weighted_makespan"] for r in rs),
            "smallest_per_round_ratio": min(r["ratio"] for r in rs),
            "largest_per_round_ratio": max(r["ratio"] for r in rs)})
(HERE / "bus-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps({"bus": summary, "regions": regions}, indent=2))
