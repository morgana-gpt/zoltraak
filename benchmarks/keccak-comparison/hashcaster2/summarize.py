import csv
import json
import re
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw"
sys.path.insert(0, str(HERE.parent))
from parse import analyze, load

prior_pairs = load(HERE.parent / "raw/checks.json")["hashes_by_size_including_warmup"]
build = load(next((HERE / "target/release/.fingerprint").glob("hashcaster2-measure-*/bin-hashcaster2-measure.json")))
origin = load(next((HERE.parent / "target/release/.fingerprint").glob("keccak-comparison-*/bin-flock.json")))
for k in ["rustc", "profile", "rustflags", "config", "compile_kind"]:
    assert build[k] == origin[k]
assert (RAW / "sha256.txt").read_text().splitlines()[1].split()[0] == (
    HERE.parent / "raw/sha256.txt").read_text().splitlines()[1].split()[0]
# The exact versions and checksums from upstream remain locked in the wrapper.
def packages(path):
    return {s.split("dependencies")[0].strip() for s in path.read_text().split("[[package]]")[1:]}
assert packages(HERE.parent / "target/hashcaster2/Cargo.lock") <= packages(HERE / "Cargo.lock")


def hc(lc, t):
    n = 1 << lc
    stem = RAW / f"hashcaster2_{lc}_{t}"
    data = load(stem.with_suffix(".json"))
    rss = load(stem.with_suffix(".rss.json"))
    assert rss["env"] == {"RAYON_NUM_THREADS":str(t)} and rss["exit_status"] == 0
    assert data["threads"] == t and data["instances"] == n and data["rounds"] == 24
    assert data["commitment"] is None and data["pcs_opening"] is None
    assert data["packed_keccaks"] == 96 and data["capacity"] == n+32
    assert data["bucket_bits"] == 6 and data["log_packed_instances"] == lc-6
    assert re.findall(r"^RUN (\d+)$", stem.with_suffix(".err").read_text(), re.M) == list("01234567")
    assert len(data["runs"]) == 8
    samples = []
    pairs = []
    for i, r in enumerate(data["runs"]):
        assert r["run"] == i and r["verified"] and r["input_claim_checked"]
        assert r["checked_outputs"] == n and r["padding_checked"] == 32
        assert r["profiled"] == (i>0)
        assert r["proof_elements"] == 24*(384+2*(data["log_packed_instances"]+9)+5+2*25)
        assert r["transcript_bytes"] == 16*r["proof_elements"]
        pairs.append((r["input_hash"], r["output_hash"]))
        if not i:
            continue
        assert r["prove_ms"] >= r["chi_ms"] + r["linrounds_ms"] > 0
        witness = r["pack_ms"] + r["witness_ms"]
        samples.append(dict(
            check=r["prove_ms"], pack=r["pack_ms"], generate=r["witness_ms"],
            witness=witness, output_claim=r["output_claim_ms"], chi=r["chi_ms"],
            linear=r["linrounds_ms"], verify=r["verify_ms"], input_check=r["input_check_ms"],
            transcript=r["transcript_bytes"], elements=r["proof_elements"],
            gkr_with_witness=witness+r["output_claim_ms"]+r["prove_ms"],
            verify_plus_input=r["verify_ms"]+r["input_check_ms"]))
    result = {k:median(r[k] for r in samples) for k in samples[0]}
    result.update(n=n, threads=t, prover="Hashcaster 2", peak_rss_B=rss["peak_rss_bytes"])
    return result, pairs, samples


rows, phases, audit = [], {}, {}
for lc in (12,16):
    for t in (1,10):
        for name in ("Hashcaster 2","Flock AG","Flock RS"):
            if name == "Hashcaster 2":
                d, pairs, runs = hc(lc,t)
            else:
                d, pairs, runs = analyze(lc,t,name,RAW)
            assert len(runs)==7
            assert [list(p) for p in pairs] == prior_pairs[str(1<<lc)]
            assert audit.setdefault(1<<lc,pairs) == pairs
            phases[f"{1<<lc} {t} {name}"] = runs
            d["check_us"] = d["check"] * 1000 / d["n"]
            d["check_per_s"] = 1000 * d["n"] / d["check"]
            d["peak_mib"] = d["peak_rss_B"] / 2**20
            rows.append(d)
assert len(rows) == 12
checks = dict(hashcaster2_gkr_verified=32, flock_full_verified=64, warmups=12, measured=84,
              threads=[1,10], ordered_input_output_digest_pairs=audit,
              compared_to_original_workload=True,
              requested_outputs_checked=sum(d["n"]*8 for d in rows),
              compiler_settings_match=True, upstream_dependencies_match=True,
              previous_flock_binary_matches=True)
for name, data in [("checks",checks),("phases",phases),("medians",rows)]:
    (RAW / (name+".json")).write_text(json.dumps(data,indent=2)+"\n")

fields = (
    "n threads prover check check_us check_per_s chi linear zerocheck lincheck "
    "witness pack generate output_claim gkr_with_witness commit opening other "
    "prove us_per_perm wall gkr_verifier input_check verify_plus_input full_verifier "
    "transcript proof pcs rest bits peak_mib peak_rss_B"
).split()
for d in rows:
    d["gkr_verifier" if d["prover"] == "Hashcaster 2" else "full_verifier"] = d["verify"]
with (HERE / "medians.csv").open("w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=fields, extrasaction="ignore", lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
