#!/usr/bin/env python3
"""Attached, bounded build/replay; never starts an RPC client or detached child."""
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

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    p = argparse.ArgumentParser()
    p.add_argument('--bundle', type=Path, required=True)
    p.add_argument('--facts', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--target-dir', type=Path, required=True)
    p.add_argument('--steps-per-tx', type=int, default=0)
    args = p.parse_args()
    assert 0 <= args.steps_per_tx <= 100000
    assert args.bundle.is_file() and args.facts.is_file()
    assert not args.output.exists()
    env = dict(os.environ, CARGO_BUILD_JOBS='4', RAYON_NUM_THREADS='4')
    active = None
    def limits():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
    def stop(*_):
        if active is not None and active.poll() is None:
            # The attached process group includes Cargo's compiler children.
            os.killpg(active.pid, signal.SIGTERM)
            try:
                active.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(active.pid, signal.SIGKILL)
                active.wait()
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    def run(command):
        nonlocal active
        active = subprocess.Popen(command, env=env, start_new_session=True, preexec_fn=limits)
        try:
            code = active.wait()
        except BaseException:
            stop()
            raise
        finally:
            if active.poll() is not None:
                active = None
        if code:
            raise subprocess.CalledProcessError(code, command)
    command = ['cargo', 'build', '--release', '--locked', '--offline', '--jobs', '4',
               '--manifest-path', str(HERE/'Cargo.toml'), '--target-dir', str(args.target_dir)]
    build_start = time.monotonic()
    run(command)
    build_seconds = time.monotonic() - build_start
    binary = args.target_dir/'release'/'rsp-offline-replay'
    provenance = {
        'bundle_sha256': digest(args.bundle), 'authenticated_parent_sha256': digest(args.facts),
        'files': {str(f.relative_to(HERE)): digest(f) for f in [HERE/'Cargo.toml', HERE/'Cargo.lock', HERE/'src/main.rs', HERE/'run.py']},
        'binary_sha256': digest(binary), 'build_command': command, 'build_seconds': build_seconds,
        'native_workers_limit': 4, 'address_space_limit_bytes': 24 << 30,
        'source_commit': subprocess.check_output(['git','-C',str(HERE),'rev-parse','HEAD'], text=True).strip(),
        'rustc_version': subprocess.check_output(['rustc','--version'], text=True).strip(),
    }
    try:
        run([str(binary), str(args.bundle), str(args.facts), str(args.output), str(args.steps_per_tx)])
    finally:
        # Keep provenance on strict read/execution failure as well as success.
        if args.output.exists():
            (args.output/'run-provenance.json').write_text(json.dumps(provenance,indent=2)+'\n')

if __name__ == '__main__':
    main()
