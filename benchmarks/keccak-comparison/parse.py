import csv
import json
import re
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw"
sys.path.insert(0, str(HERE.parent / "common"))
import timings


def load(path):
    return json.loads(path.read_text())


def analyze(lc, t, backend, raw=RAW):
    base = "ours_rmfe16" if backend == "Tiled" else "flock_" + backend[-2:].lower()
    stem = raw / f"{base}_{lc}_{t}"
    d = load(stem.with_suffix(".json"))
    rss = load(stem.with_suffix(".rss.json"))
    trace = stem.with_suffix(".err").read_text()
    assert re.findall(r"^RUN (\d+)$", trace, re.M) == list("01234567")
    assert rss["exit_status"] == 0 and rss["peak_rss_bytes"] > 0
    assert d["instances"] == 1 << lc and d["log_inv_rate"] == 1 and d["threads"] == t
    n = d["instances"]
    tiled = backend == "Tiled"
    records = [d["warmup"], *d["runs"]] if tiled else d["runs"]
    assert len(records) == 8
    for i, rec in enumerate(records):
        assert rec["run"] == i and rec["verified"] is True
        assert rec["proof_bytes"] == rec["pcs_bytes"] + rec["other_bytes"]
        assert rec["pcs_bytes"] > 0 and rec["other_bytes"] > 0
        if not tiled:
            assert rec["checked_outputs"] == n
    hashes = [(rec["input_hash"],rec["output_hash"]) for rec in records]
    assert len(set(hashes)) == 8
    assert all(len(x)==64 for pair in hashes for x in pair)
    rates = [1,4,7] if lc == 12 else [1,4,7,10]
    if tiled:
        p = d["shape"]
        assert p["whir_rates"] == rates and p["profile"]["boolean"] == "Rmfe16"
        assert p["witness_words"] == n*75 and p["query_grinding_bits"] == 17
        bits = p["committed_words"] * 64 // n
        times = timings.tiled(raw, "rmfe16", lc, t)
    else:
        assert rss["env"] == {"RAYON_NUM_THREADS": str(t), "PCS_TRACE": "1"}
        assert d["embedded_toml"] == (HERE / f'configs/m{lc+16}_fast.toml').read_text()
        levels = d["embedded_config"]["levels"]
        assert [lv["log_inv_rate"] for lv in levels] == rates
        assert all(lv["grinding_bits"] == 17 for lv in levels)
        assert d["pcs_params"]["profile"] == "fast" and d["pcs_params"]["m"] == lc+16
        assert d["pcs_params"]["num_lanes"] == 42 and d["log_batch_size"] == 6
        for label in ["witgen","compact q","commit:", "  zerocheck:", "  lincheck:",
                      "boolean zerocheck + lincheck", "open (", "TOTAL "]:
            assert trace.count("[prove_union] " + label) == 8, (stem,label)
        bits = d["committed_bits_per_permutation"]
        times = timings.flock(raw, base[-2:], lc, t)
    assert len(times) == 7
    rows = []
    for row, rec in zip(times,records[1:]):
        if tiled:
            sp = rec["profile"]
            prefix = sp["Tiled paired Keccak rounds 11 through 1"][1]
            base_check = sp["Tiled packed Keccak base with R1CS"][1]
            assert prefix>0 and base_check>0
            row["check"] += prefix
            row["other"] -= prefix
            row["gkr"] = prefix + base_check
            row["tiling"] = sp["Initial tiling"][1]
        else:
            # The historical encoder prepares the witness outside the union call.
            # The small native "witgen" span here packs the already built slot.
            row["witness"] += rec["witness_ms"]
            assert row["zerocheck"]>0 and row["lincheck"]>0
        wall = rec["prove_ms"] + (row["witness"] if tiled else 0)
        row.update(wall=wall, wall_us_per_perm=wall*1000/n, verify=rec["verify_ms"], proof=rec["proof_bytes"],
                   pcs=rec["pcs_bytes"], rest=rec["other_bytes"],
                   total=row["witness"] + row["prove"],
                   us_per_perm=row["prove"]*1000/n,
                   total_us_per_perm=(row["prove"]+row["witness"])*1000/n)
        assert all(row[k] > 0 for k in ["commit","check","opening","prove","verify"])
        assert abs(row["commit"]+row["check"]+row["opening"]+row["other"]-row["prove"]) < 1e-6
        rows.append(row)
    out = {k:median(r[k] for r in rows) for k in rows[0]}
    assert out["proof"] == out["pcs"] + out["rest"]
    out.update(n=n, threads=t, prover=backend, bits=bits, peak_rss_B=rss["peak_rss_bytes"])
    return out, hashes, rows


if __name__ == "__main__":
    results, samples, checks = [], {}, {}
    for lc in [12,16]:
        for threads in [1,10]:
            for name in ["Tiled", "Flock AG","Flock RS"]:
                row, pairs, runs = analyze(lc, threads, name)
                key = str(1 << lc)
                assert checks.setdefault(key,pairs) == pairs, (lc,threads,name)
                results.append(row)
                samples[f"{key} {threads} {name}"]=runs
    assert len(results)==12
    for file,obj in [("medians",results),("samples",samples),("checks",dict(
            verified_proofs=96,measured_proofs=84,warmups=12,
            compared_batches=16, hashes_by_size_including_warmup=checks))]:
        (RAW/f"{file}.json").write_text(json.dumps(obj,indent=2)+"\n")
    with (HERE/"medians.csv").open("w",newline="") as f:
        keys = "n threads prover witness commit check zerocheck lincheck opening other prove us_per_perm total total_us_per_perm wall wall_us_per_perm verify proof pcs rest bits peak_rss_B gkr tiling".split()
        writer=csv.DictWriter(f,fieldnames=keys,extrasaction="ignore",lineterminator="\n")
        writer.writeheader()
        writer.writerows(results)
