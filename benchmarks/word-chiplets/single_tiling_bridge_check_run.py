#!/usr/bin/env python3
"""Freeze actual Cargo artifacts and run the intermediate stock bridge gate."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cargo_json", type=Path)
    parser.add_argument("compiled_source_commit")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    compiled_source = subprocess.check_output(["git","rev-parse","--verify",args.compiled_source_commit+"^{commit}"],
                                              cwd=root,text=True).strip()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    frozen = output/"runtime"
    frozen.mkdir()
    libraries = []
    seen = set()
    for line in args.cargo_json.read_text().splitlines():
        record = json.loads(line)
        if record.get("reason") != "compiler-artifact":
            continue
        for filename in record["filenames"]:
            source = Path(filename)
            if source.suffix not in {".rlib", ".so", ".dylib"} or source in seen:
                continue
            seen.add(source)
            target = frozen/source.name
            if target.exists() and sha(target) != sha(source):
                raise RuntimeError("duplicate artifact basename with different content")
            shutil.copy2(source, target)
            libraries.append({"target":record["target"]["name"],"package_id":record["package_id"],
                              "features":record["features"],"source":str(source),"frozen":str(target),
                              "sha256":sha(target),"bytes":target.stat().st_size})
    runtime = {"compiled_source_commit":compiled_source,"libraries":libraries,
               "cargo_json_sha256":sha(args.cargo_json)}
    (output/"runtime-manifest.json").write_text(json.dumps(runtime,indent=2)+"\n")
    shutil.copy2(args.cargo_json,output/"cargo-artifacts.jsonl")
    driver = Path(__file__).with_name("single_tiling_bridge_check.rs").resolve()
    binary = output/"single-tiling-bridge-check"
    build = ["rustc","--edition=2024","-O","-C","target-cpu=native",str(driver)]
    for name, alias in [("rcs","rcs"),("serde_json","serde_json"),("experimental_parallel","parallel"),("rayon","rayon")]:
        library, = [library for library in libraries if library["target"] == name]
        build += ["--extern",f"{alias}={library['frozen']}"]
    build += ["-L",f"dependency={frozen}","-o",str(binary)]
    with (output/"driver-build.log").open("w") as log:
        subprocess.run(build,check=True,stdout=log,stderr=subprocess.STDOUT)
    command = [str(binary),str(output/"result")]
    with (output/"run.log").open("w") as log:
        child = subprocess.Popen(command,stdout=log,stderr=subprocess.STDOUT,
                                 env={**os.environ,"RAYON_NUM_THREADS":"4"},preexec_fn=cap,start_new_session=True)
        try:
            _,status,usage = os.wait4(child.pid,0)
            child.returncode=os.waitstatus_to_exitcode(status)
        except BaseException:
            try:os.killpg(child.pid,signal.SIGTERM)
            except ProcessLookupError:pass
            try:child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid,signal.SIGKILL);child.wait()
            raise
    if child.returncode:
        raise subprocess.CalledProcessError(child.returncode,command)
    report = json.loads((output/"result/report.json").read_text())
    assert report["complete_valid_proofs"] == 4 and report["generated_false_proofs"] == 28
    assert len(report["positives"]) == 4 and len(report["negatives"]) == 28
    assert all(proof["accepted"] for proof in report["positives"])
    assert all(proof["generated_false_proof"] and proof["rejected"] for proof in report["negatives"])
    assert report["native_workers"] == report["rayon_workers"] == 4
    manifest = {"runtime":runtime,"commands":[build,command],"driver_sha256":sha(driver),
                "runner_sha256":sha(Path(__file__).resolve()),"report_sha256":sha(output/"result/report.json"),
                "complete_valid_proofs":4,"actual_false_proofs":28,"trailing_rejections":4,
                "process_exit_code":child.returncode,"peak_rss_kib":usage.ru_maxrss,
                "proof_files":{path.name:sha(path) for path in sorted((output/"result").glob("*.proof.json"))}}
    (output/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    print(json.dumps({"passed":True,"valid":4,"actual_false":28,"output":str(output)}))


if __name__ == "__main__":
    main()
