#!/usr/bin/env python3
"""Build the isolated advice emitter; do not replay or change the RCS runtime."""
import argparse
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess
import sys
import time

ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')
CRATE = 'tools/ethproofs-offline-replay'
PARENT_CAP = 256 << 20
GROUP_RSS_LIMIT = (24 << 30) - PARENT_CAP
MINIMUM_FREE_DISK = 8 << 30


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pin(path):
    path = Path(path).resolve()
    with path.open('rb') as stream:
        sha = hashlib.file_digest(stream, 'sha256').hexdigest()
    return dict(path=str(path), bytes=path.stat().st_size, sha256=sha)


def git(root, *arguments):
    return subprocess.check_output(['git', *arguments], cwd=root,
        text=True, timeout=15).strip()


def save(path, value):
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    os.replace(temporary, path)


def group_rss(group):
    """Observed process-group RSS; shared pages can be conservatively counted twice."""
    pages = 0
    for item in Path('/proc').iterdir():
        if not item.name.isdigit():
            continue
        try:
            fields = (item / 'stat').read_text().rsplit(')', 1)[1].split()
            if int(fields[2]) == group:
                pages += max(0, int(fields[21]))
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            pass
    return pages * os.sysconf('SC_PAGE_SIZE')


def interrupted(*_):
    raise KeyboardInterrupt


def build(command, root, environment, output, timeout, started):
    parent, child, peak = os.getpid(), None, 0
    def setup(mask):
        resource.setrlimit(resource.RLIMIT_AS, (GROUP_RSS_LIMIT, GROUP_RSS_LIMIT))
        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(1, signal.SIGKILL, 0, 0, 0) != 0 or os.getppid() != parent:
            os._exit(125)
        signal.pthread_sigmask(signal.SIG_SETMASK, mask)
    try:
        with (output / 'cargo-build.log').open('w') as log:
            mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
            try:
                child = subprocess.Popen(command, cwd=root, env=environment, stdout=log,
                    stderr=subprocess.STDOUT, start_new_session=True,
                    preexec_fn=lambda: setup(mask))
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, mask)
            started(child.pid)
            deadline = time.monotonic() + timeout
            while True:
                pid, status, usage = os.wait4(child.pid, os.WNOHANG)
                if pid:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    return dict(returncode=child.returncode, observed_peak_group_rss_bytes=peak,
                        direct_child_maxrss_kib=usage.ru_maxrss, reaped=True)
                peak = max(peak, group_rss(child.pid))
                require(peak <= GROUP_RSS_LIMIT, 'Observed build group RSS exceeded budget')
                require(shutil.disk_usage(output).free >= MINIMUM_FREE_DISK,
                    'Stop build before consuming the remaining shared disk space')
                require(time.monotonic() < deadline, 'Attached build deadline exceeded')
                time.sleep(0.25)
    finally:
        if child is not None:
            handlers = {sig: signal.signal(sig, signal.SIG_IGN)
                for sig in (signal.SIGTERM, signal.SIGINT)}
            try:
                for signum in (signal.SIGTERM, signal.SIGKILL):
                    try:
                        os.killpg(child.pid, signum)
                    except ProcessLookupError:
                        pass
                    if child.returncode is None:
                        try:
                            child.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            pass
                child.wait()
            finally:
                for signum, handler in handlers.items():
                    signal.signal(signum, handler)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('source-root', 'cargo', 'rustc', 'target-dir', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--timeout-seconds', type=int, default=2400)
    args = parser.parse_args()
    for signum in (signal.SIGTERM, signal.SIGINT):
        signal.signal(signum, interrupted)
    root, output, target = args.source_root.resolve(), args.output.resolve(), args.target_dir.resolve()
    require(1 <= args.timeout_seconds <= 3600, 'Bounded build deadline required')
    require(len(args.source_commit) == 40 and git(root, 'rev-parse', 'HEAD') == args.source_commit,
        'Exact committed source root required')
    require(not git(root, 'status', '--porcelain', '--untracked-files=all', '--', CRATE),
        'Crate sources must be committed and clean')
    files = git(root, 'ls-files', '--', CRATE).splitlines()
    require({f'{CRATE}/Cargo.toml', f'{CRATE}/Cargo.lock', f'{CRATE}/src/main.rs'} <= set(files),
        'Complete isolated crate and lock required')
    require(ARTIFACT_ROOT in output.parents and ARTIFACT_ROOT in target.parents
        and not output.exists() and target != output and output not in target.parents
        and target not in output.parents, 'Separate external output and build cache required')
    require(args.cargo.resolve().is_file() and args.rustc.resolve().is_file(),
        'Actual toolchain binaries required')
    output.mkdir(parents=True)
    target.mkdir(parents=True, exist_ok=True)
    with (target / '.advice-build.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        temporary = output / 'tmp'
        temporary.mkdir()
        environment = dict(os.environ, RUSTC=str(args.rustc.resolve()),
            CARGO_BUILD_JOBS='4', RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4',
            OMP_THREAD_LIMIT='4', OMP_DYNAMIC='FALSE', TMPDIR=str(temporary),
            RUSTFLAGS='', CARGO_ENCODED_RUSTFLAGS='')
        command = [str(args.cargo.resolve()), 'build', '--release', '--locked', '--offline', '--jobs', '4',
            '--manifest-path', str(root / CRATE / 'Cargo.toml'), '--target-dir', str(target)]
        manifest = dict(schema_version=1, scope=__doc__, completed=False,
            source_commit=args.source_commit, sources={name: pin(root / name) for name in files},
            runner=pin(__file__), cargo=pin(args.cargo), rustc=pin(args.rustc),
            command=command, target_directory=str(target), build_workers=4,
            rss_limit_bytes=GROUP_RSS_LIMIT, rss_limit_is_sampled=True,
            per_process_address_space_limit_bytes=GROUP_RSS_LIMIT,
            minimum_free_disk_bytes=MINIMUM_FREE_DISK, timeout_seconds=args.timeout_seconds,
            execution_performed=False, rcs_runtime_rebuilt=False, rcs_proof_verified=False)
        save(output / 'manifest.json', manifest)
        resource.setrlimit(resource.RLIMIT_AS, (PARENT_CAP, 24 << 30))
        started_at = time.monotonic()
        try:
            def started(pid):
                manifest['active_pid'] = pid
                save(output / 'manifest.json', manifest)
                print(json.dumps(dict(event='build_started', pid=pid)), flush=True)
            result = build(command, root, environment, output, args.timeout_seconds, started)
            manifest.pop('active_pid', None)
            manifest['build'] = result
            require(result['returncode'] == 0, 'Cargo build failed; retain log and stop')
            for name, original in manifest['sources'].items():
                require(pin(root / name) == original, 'Crate source changed during build')
            destination = output / 'ethproofs-offline-replay'
            shutil.copy2(target / 'release/ethproofs-offline-replay', destination)
            manifest.update(completed=True, binary=pin(destination))
        except BaseException as error:
            active = manifest.pop('active_pid', None)
            if active is not None:
                manifest['stopped_child'] = dict(pid=active,
                    process_group_terminated_and_direct_child_reaped=True)
            manifest['failure'] = repr(error)
            save(output / 'manifest.json', manifest)
            print(json.dumps(dict(event='build_failed', error=repr(error), output=str(output))), flush=True)
            return 130 if isinstance(error, KeyboardInterrupt) else 1
        finally:
            manifest['build_wall_seconds'] = time.monotonic() - started_at
            save(output / 'manifest.json', manifest)
        print(json.dumps(dict(event='build_passed', output=str(output))), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
