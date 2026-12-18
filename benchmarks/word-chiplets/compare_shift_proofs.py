#!/usr/bin/env python3
"""Check identical inputs and proof hashes after a transcript-neutral rerun."""
import argparse
import hashlib
import json
from pathlib import Path


def records(root):
    report = json.loads((root / "report.json").read_text())
    result = {}
    for sample in report["samples"]:
        key = (sample["phase"], sample["direction"], sample["method"], sample["count"], sample["round"])
        if key in result or not sample["accepted"]:
            raise ValueError("duplicate or unverified sample")
        path = root / "proofs" / Path(sample["proof_file"]).name
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        result[key] = {"semantic_checksum": sample["semantic_checksum_noncryptographic"],
                       "frame_checksum": sample["frame_checksum_noncryptographic"],
                       "primary_bytes": sample["primary_bytes"], "live_image_bytes": sample["live_image_bytes"],
                       "padded_image_bytes": sample["padded_image_bytes"], "proof_sha256": digest}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="directory containing baseline report.json and proofs/")
    parser.add_argument("rerun", type=Path, help="directory containing rerun report.json and proofs/")
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    before, after = records(args.baseline), records(args.rerun)
    if before.keys() != after.keys():
        raise ValueError("sample sets differ")
    rows = []
    for key in sorted(before):
        if any(before[key][name] != after[key][name] for name in before[key] if name != "proof_sha256"):
            raise ValueError(f"inputs or public shape differ: {key}")
        rows.append({"phase": key[0], "direction": key[1], "method": key[2], "count": key[3], "round": key[4],
                     "baseline_sha256": before[key]["proof_sha256"], "rerun_sha256": after[key]["proof_sha256"],
                     "identical": before[key]["proof_sha256"] == after[key]["proof_sha256"]})
    report = {"baseline": str(args.baseline), "rerun": str(args.rerun), "matched_input_and_shape_samples": len(rows),
              "identical_proofs": sum(row["identical"] for row in rows), "proofs": rows}
    args.out.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({name: report[name] for name in ["matched_input_and_shape_samples", "identical_proofs"]}))
    if report["identical_proofs"] != len(rows):
        raise ValueError("a full proof stream changed; inspect the retained comparison")


if __name__ == "__main__":
    main()
