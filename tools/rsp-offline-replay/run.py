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
import sys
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
    p.add_argument('--resource-advice', action='store_true')
    p.add_argument('--resource-reference', type=Path)
    p.add_argument('--resource-steps', type=Path)
    args = p.parse_args()
    assert 0 <= args.steps_per_tx <= 100000
    assert args.bundle.is_file() and args.facts.is_file()
    assert not args.output.exists()
    if args.resource_advice:
        assert args.resource_reference is not None and args.resource_steps is not None
    else:
        assert args.resource_reference is None and args.resource_steps is None
    # Match the checked host replay cache (its fingerprint has no Rust flags).
    env = dict(os.environ, CARGO_BUILD_JOBS='4', RAYON_NUM_THREADS='4',
               RUSTFLAGS='', CARGO_ENCODED_RUSTFLAGS='')
    active = None
    def limits():
        resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))
    def cleanup():
        nonlocal active
        if active is None:
            return
        term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        interrupt = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            try:
                os.killpg(active.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                active.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
            # Kill descendants even if Cargo/rustc itself already exited.
            try:
                os.killpg(active.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            active.wait()
        finally:
            active = None
            signal.signal(signal.SIGTERM, term)
            signal.signal(signal.SIGINT, interrupt)
    def stop(*_):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    def run(command):
        nonlocal active
        active = subprocess.Popen(command, env=env, start_new_session=True, preexec_fn=limits)
        try:
            code = active.wait()
        except BaseException:
            cleanup()
            raise
        finally:
            if active is not None and active.poll() is not None:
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
        'files': {str(f.relative_to(HERE)): digest(f) for f in [HERE/'Cargo.toml', HERE/'Cargo.lock', HERE/'run.py',
                  *sorted((HERE/'src').glob('*.rs')), HERE/'check_resource_advice.py']},
        'binary_sha256': digest(binary), 'build_command': command, 'build_seconds': build_seconds,
        'native_workers_limit': 4, 'address_space_limit_bytes': 24 << 30,
        'rustflags': '', 'steps_per_tx': args.steps_per_tx, 'resource_advice': args.resource_advice,
        'source_commit': subprocess.check_output(['git','-C',str(HERE),'rev-parse','HEAD'], text=True).strip(),
        'rustc_version': subprocess.check_output(['rustc','--version'], text=True).strip(),
    }
    try:
        replay = [str(binary), str(args.bundle), str(args.facts), str(args.output), str(args.steps_per_tx)]
        if args.resource_advice:
            replay.append('--resource-advice')
        run(replay)
        if args.resource_advice:
            run([sys.executable, str(HERE/'check_resource_advice.py'),
                 '--reference', str(args.resource_reference), '--steps', str(args.resource_steps),
                 '--capture', str(args.output), '--output', str(args.output/'resource-comparison.json')])
            provenance['resource_comparison_sha256'] = digest(args.output/'resource-comparison.json')
    finally:
        # Keep provenance on strict read/execution failure as well as success.
        if args.output.exists():
            (args.output/'run-provenance.json').write_text(json.dumps(provenance,indent=2)+'\n')

if __name__ == '__main__':
    main()
