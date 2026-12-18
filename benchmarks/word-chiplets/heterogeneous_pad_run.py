#!/usr/bin/env python3
"""Run the two-pattern heterogeneous synthetic calibration; no backend rebuild."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PINNED = "74f7da4fa67f2c29d69c0b5fbdc71f8851c16675"


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(_signal, _frame):
    raise KeyboardInterrupt


def run_attached(command, log, environment):
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT, env=environment, preexec_fn=cap)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return child.returncode, usage
    except BaseException:
        old_term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        old_int = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait()
            else:
                child.wait()
        finally:
            signal.signal(signal.SIGTERM, old_term)
            signal.signal(signal.SIGINT, old_int)
        raise


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime-manifest", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError("Proof data must remain outside the checkout")
    output.mkdir(parents=True, exist_ok=False)
    original = json.loads(args.runtime_manifest.read_text())
    if original.get("compiled_source_commit", original.get("source_commit")) != PINNED:
        raise ValueError("Expected the reviewed native conditional-local runtime")
    libraries = {}
    for record in original["libraries"]:
        if digest(record["frozen"]) != record["sha256"]:
            raise ValueError(f"Frozen library changed: {record['target']}")
        if record["target"] in {"rcs", "experimental_parallel", "experimental_primitives", "rayon", "serde_json", "tracing", "verifier", "serde"}:
            if record["target"] in libraries:
                raise ValueError("Ambiguous selected library")
            libraries[record["target"]] = Path(record["frozen"])
    shape_command = ["python3",str(HERE/"heterogeneous_pad_shape.py"),"--output",str(output/"shape.json")]
    with (output/"shape.log").open("w") as log:
        status, _ = run_attached(shape_command,log,dict(os.environ))
        if status:
            raise RuntimeError((output/"shape.log").read_text())
    executable = output / "heterogeneous-pad"
    command = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", "target-cpu=native",
               str(HERE / "heterogeneous_pad.rs"), "-L", f"dependency={libraries['rcs'].parent}", "-o", str(executable)]
    for alias, target in [("rcs", "rcs"), ("parallel", "experimental_parallel"), ("primitives", "experimental_primitives"),
                          ("rayon", "rayon"), ("serde_json", "serde_json"), ("tracing", "tracing"), ("leanvm_verifier", "verifier"), ("serde", "serde")]:
        command += ["--extern", f"{alias}={libraries[target]}"]
    environment = dict(os.environ, RAYON_NUM_THREADS="4")
    manifest = dict(scope=__doc__, runtime_source_commit=PINNED,
                    runtime_manifest_sha256=digest(args.runtime_manifest),
                    driver_source_commit=subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                    source_sha256={str(path.relative_to(ROOT)):digest(path) for path in [HERE/"heterogeneous_pad.rs",HERE/"heterogeneous_pad_run.py",HERE/"heterogeneous_pad_shape.py",HERE.parent/"common-layer-profile/support/profile.rs"]},
                    compile=command, shape_command=shape_command, shape_sha256=digest(output/"shape.json"), native_workers=4, rayon_workers=4, address_space_cap_bytes=24<<30,
                    no_backend_rebuild=True, no_N256_substitution=True)
    with (output/"build.log").open("w") as log:
        status, _ = run_attached(command, log, environment)
        if status:
            raise RuntimeError((output/"build.log").read_text())
    started=time.monotonic()
    with (output/"run.log").open("w") as log:
        status,usage=run_attached([str(executable),str(output/"result"),str(output/"shape.json")], log, environment)
    manifest.update(returncode=status,wall_seconds=time.monotonic()-started,peak_rss_kib=usage.ru_maxrss,
                    executable_sha256=digest(executable),result_sha256={str(path.relative_to(output)):digest(path) for path in (output/"result").iterdir()})
    (output/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
    if status:
        raise RuntimeError((output/"run.log").read_text())
    print(json.dumps({"output":str(output),"returncode":status,"wall_seconds":manifest["wall_seconds"]}))


if __name__ == "__main__":
    main()
