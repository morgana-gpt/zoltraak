"""Read one xmss_bitz JSONL sweep from stdin and write one CSV row per size."""
import csv
import json
import math
import statistics
import sys
from collections import defaultdict

groups = defaultdict(lambda: defaultdict(dict))
layouts = {}
for line in sys.stdin:
    row = json.loads(line)
    layout = row["layout"]
    n = layout["products"]
    assert layouts.setdefault(n, layout) == layout
    sample = row["sample"]
    trial = groups[n][row["pass"]]
    assert sample["case"] not in trial
    trial[sample["case"]] = sample


def span(sample, name):
    return sample["spans"][name][1]


def stages(sample):
    # Disjoint spans only. Exclude OOD sampling and the WHIR opening,
    # whose nonce searches vary from transcript to transcript.
    names = ["Tiled scatter and linear maps", "Tiled commitment", "Mul256 reduction",
             "Tiled paired Keccak rounds 11 through 1", "Tiled common quadratic layer",
             "Tiled universal contraction", "Initial tiling"]
    return sum(span(sample, name) for name in names)


def keccak(sample):
    return (span(sample, "Tiled paired Keccak rounds 11 through 1")
            + span(sample, "Tiled packed Keccak base with R1CS")
            - span(sample, "Shared base callback"))


def summarize(n):
    layout = layouts[n]
    raw, prof = [], []
    for trial in groups[n].values():
        base, copy, mixed, isolated = (trial[c] for c in ("base", "copy", "mixed", "isolated"))
        if not mixed["spans"]:
            separate = base["prove"] + isolated["prove"]
            raw.append(dict(base=base["prove"], isolated=isolated["prove"],
                            separate=separate, mixed=mixed["prove"], copy=copy["prove"],
                            delta=mixed["prove"]-separate, base_verify=base["verify"],
                            mixed_verify=mixed["verify"], isolated_verify=isolated["verify"],
                            base_bytes=base["bytes"], mixed_bytes=mixed["bytes"],
                            isolated_bytes=isolated["bytes"]))
            continue
        blocks = layout["blocks"]
        assert span_count(mixed) == span_count(isolated) == 1
        assert sum(blocks) == n
        bus = "Tiled product preparation"
        prof.append(dict(base_stages=stages(base), mixed_stages=stages(mixed),
                         copy_delta=stages(copy)-stages(base),
                         bus_delta=span(copy, bus)-span(base, bus),
                         extra=stages(mixed)-stages(base)-isolated["prove"],
                         bitz=span(mixed, "Mul256 reduction"),
                         to_binary=span(mixed, "Mul256 to binary"),
                         gkr=span(mixed, "Prove GKR"), isolated_gkr=span(isolated, "Prove GKR"),
                         keccak_us=1000*keccak(mixed)/layout["keccak"],
                         mul_us=1000*span(mixed, "Mul256 reduction")/n,
                         gkr_us=1000*span(mixed, "Prove GKR")/n,
                         base_commit=span(base, "Tiled commitment"),
                         mixed_commit=span(mixed, "Tiled commitment"),
                         base_pcs=span(base, "Tiled PCS opening"),
                         mixed_pcs=span(mixed, "Tiled PCS opening")))
    b = (n-1).bit_length()
    stride = 1 << (min(24, (3*(b+10)+4)//5)-6)
    result = dict(xmss=layout["xmss"], keccak=layout["keccak"], products=n,
                  storage_blocks=len(layout["blocks"]), gkr_runs=span_count(mixed),
                  padded=1 << b, active_slots=((n+stride-1)//stride)*stride,
                  words=layout["words"],
                  word_bits=layout["word_bits"][1], tiles=layout["tiles"][1],
                  sites=sum(layout["ports"]), callers=sum(bool(x) for x in layout["ports"]),
                  raw_trials=len(raw), trace_trials=len(prof))
    for trials in [raw, prof]:
        for key in trials[0]:
            result[key] = round(statistics.median(t[key] for t in trials), 4)
    for key in ("gkr", "bitz", "copy_delta"):
        median = statistics.median(t[key] for t in prof)
        result[key+"_mad"] = round(statistics.median(abs(t[key]-median) for t in prof), 4)
    deltas = [t["delta"] for t in raw]
    result["mean_delta"] = round(statistics.mean(deltas), 3)
    if len(raw) > 1:
        result["delta_se"] = round(statistics.stdev(deltas)/math.sqrt(len(raw)), 3)
    return result


def span_count(sample):
    return sample["spans"]["Prove GKR"][0]


rows = [summarize(n) for n in sorted(groups)]
writer = csv.DictWriter(sys.stdout, fieldnames=rows[0], lineterminator="\n")
writer.writeheader()
writer.writerows(rows)
