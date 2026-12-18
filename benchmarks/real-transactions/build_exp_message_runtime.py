#!/usr/bin/env python3
"""Rebuild only RCS for the reviewed additive EXP recipe API, using frozen91 dependencies."""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time

PARENT_COMMIT = '40975fb1eab0be883f924073c25b926482462bd1'
PARENT_SHA = '91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48'
API_COMMIT = 'b852ad36e1dc1cc22a50cdca0db69bcda974ebf8'
API_SHA = {
    'src/programs/evm/exponentiation.rs': '2a24e937e2dfaa80a28385bd51c5d221ce8a4816405362a53cb964db68534348',
    'src/programs/evm/message_plan.rs': '458771796203ea9794a175cbaa6b65e4230a9a5874b0aaa641d407a8e7243bdf',
}
COMPILER_LOG_SHA = {
    'compiler_version.log': '778fbc643a806f0dd123c056e66201d7e8a56a61928ec0a33171be8d6c2d5a37',
    'compiler_cfg.log': 'e2b72e2bfebe45eb72f20fc965f7c487a649869737083db4b1103c8cb7c1bdf6',
}
ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def git(root, *args):
    return subprocess.check_output(['git', *args], cwd=root, text=True, timeout=15).strip()


def save(path, value):
    temporary = path.with_suffix(path.suffix + '.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    os.replace(temporary, path)


def cancelled(*_):
    raise KeyboardInterrupt


def attached(command, log, root, environment, timeout, started):
    """One compiler process group, bounded and reaped even during interruption."""
    parent, child = os.getpid(), None
    def setup(mask):
        cap = (24 << 30) - (256 << 20)
        resource.setrlimit(resource.RLIMIT_AS, (cap, cap))
        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(1, signal.SIGKILL, 0, 0, 0) != 0 or os.getppid() != parent:
            os._exit(125)
        signal.pthread_sigmask(signal.SIG_SETMASK, mask)
    try:
        mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            child = subprocess.Popen(command, cwd=root, env=environment, stdout=log,
                stderr=subprocess.STDOUT, start_new_session=True, preexec_fn=lambda: setup(mask))
        finally:
            signal.pthread_sigmask(signal.SIG_SETMASK, mask)
        started(child.pid)
        deadline = time.monotonic() + timeout
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                child.returncode = os.waitstatus_to_exitcode(status)
                return child.returncode, usage.ru_maxrss
            if time.monotonic() >= deadline:
                raise TimeoutError(f'Compiler phase exceeded {timeout}s')
            time.sleep(0.05)
    finally:
        if child is not None:
            handlers = {sig: signal.signal(sig, signal.SIG_IGN) for sig in (signal.SIGTERM, signal.SIGINT)}
            try:
                for sig in (signal.SIGTERM, signal.SIGKILL):
                    try:
                        os.killpg(child.pid, sig)
                    except ProcessLookupError:
                        pass
                    if child.returncode is None:
                        try:
                            child.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            pass
                child.wait()
            finally:
                for sig, handler in handlers.items():
                    signal.signal(sig, handler)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('source-root', 'parent-runtime-manifest', 'rustc', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--timeout-seconds', type=int, default=1200)
    args = parser.parse_args()
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, cancelled)
    require(1 <= args.timeout_seconds <= 1800, 'Bounded build timeout required')
    root, output, rustc = args.source_root.resolve(), args.output.resolve(), args.rustc.resolve()
    require(rustc.is_file() and rustc.name == 'rustc', 'Provide the actual rustc binary, not a rustup proxy')
    require(git(root, 'rev-parse', 'HEAD') == args.source_commit and len(args.source_commit) == 40,
        'Actual committed build root differs from requested source commit')
    require(digest(args.parent_runtime_manifest) == PARENT_SHA, 'Frozen parent runtime manifest differs')
    parent = json.loads(args.parent_runtime_manifest.read_bytes())
    require(parent['completed'] and parent['source_commit'] == parent['compiled_source_commit'] == PARENT_COMMIT
        and len(parent['libraries']) == 92, 'Frozen409 runtime identity/population differs')
    paths = sorted(parent['source_sha256'])
    require(paths == sorted(git(root, 'ls-files', '--', 'src').splitlines()), 'Core source file set changed')
    require(not git(root, 'status', '--porcelain', '--untracked-files=all', '--', 'src',
        *parent['dependency_tree_invariants']), 'Build sources/dependency trees must be committed and clean')
    actual = {}
    for relative in paths:
        actual[relative] = digest(root / relative)
        require(actual[relative] == API_SHA.get(relative, parent['source_sha256'][relative]),
            f'Unreviewed core source bytes: {relative}')
    require(set(API_SHA) <= set(paths), 'Reviewed API files missing from frozen core source set')
    dependencies = {}
    for relative, expected in parent['dependency_tree_invariants'].items():
        dependencies[relative] = git(root, 'rev-parse', f'HEAD:{relative}')
        require(dependencies[relative] == expected, f'Dependency description/source changed: {relative}')
    for record in parent['libraries']:
        require(digest(record['frozen']) == record['sha256'], f'Frozen library changed: {record["target"]}')
    old_rcs = [record for record in parent['libraries'] if record['target'] == 'rcs']
    require(len(old_rcs) == 1, 'Parent RCS library identity is ambiguous')
    old_rcs = old_rcs[0]
    require(sorted(old_rcs['features']) == ['axis-bench','bitz','default','prover','word-chiplets'],
        'Parent RCS feature profile differs')
    compiler_logs = {}
    for name, expected in COMPILER_LOG_SHA.items():
        path = args.parent_runtime_manifest.resolve().parent / name
        require(digest(path) == expected, f'Frozen compiler provenance log differs: {name}')
        compiler_logs[name] = dict(path=str(path), sha256=expected)
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'Fresh external HDD runtime output required')
    output.mkdir(parents=True)
    runtime_dir = output / 'runtime'
    runtime_dir.mkdir()
    frozen, substitutions = [], {}
    for record in parent['libraries']:
        if record['target'] == 'rcs':
            continue
        destination = runtime_dir / Path(record['frozen']).name
        os.link(record['frozen'], destination)
        require(digest(destination) == record['sha256']
            and destination.stat().st_ino == Path(record['frozen']).stat().st_ino
            and destination.stat().st_dev == Path(record['frozen']).stat().st_dev,
            'Dependency hardlink/hash differs; no copy/rebuild fallback')
        frozen.append(dict(record, frozen=str(destination)))
        substitutions[record['frozen']] = str(destination)
    require(len(frozen) == 91, 'Exact91 frozen dependencies required')
    package = dict(parent['package_environment'])
    package['CARGO_MANIFEST_DIR'] = str(root)
    package['CARGO_MANIFEST_PATH'] = str(root / 'Cargo.toml')
    require(package['CARGO_BUILD_JOBS'] == package['RAYON_NUM_THREADS'] == '4', 'Parent worker profile differs')
    environment = dict(os.environ, **package, OMP_NUM_THREADS='4')
    built = runtime_dir / f'librcs-{args.source_commit[:16]}.rlib'
    command = list(parent['build_command'])
    require(command[0] == 'rustc', 'Frozen command is not direct rustc')
    command[0] = str(rustc)
    old_lib = str(Path(parent['source_root']) / 'src/lib.rs')
    require(command.count(old_lib) == 1, 'Frozen root source argument differs')
    command[command.index(old_lib)] = str(root / 'src/lib.rs')
    command[command.index('-o') + 1] = str(built)
    old_search = f'dependency={Path(old_rcs["frozen"]).parent}'
    require(command.count(old_search) == 1, 'Frozen dependency search path differs')
    command[command.index(old_search)] = f'dependency={runtime_dir}'
    metadata = f'metadata={PARENT_COMMIT[:16]}'
    require(command.count(metadata) == 1, 'Frozen crate metadata differs')
    command[command.index(metadata)] = f'metadata={args.source_commit[:16]}'
    aliases = {}
    by_path = {record['frozen']: record for record in parent['libraries'] if record['target'] != 'rcs'}
    for index, word in enumerate(command):
        if word == '--extern':
            alias, previous = command[index + 1].split('=', 1)
            require(previous in substitutions and alias not in aliases, 'Unknown/duplicate frozen direct dependency')
            aliases[alias] = by_path[previous]['target']
            command[index + 1] = f'{alias}={substitutions[previous]}'
    require(aliases == parent['direct_aliases'], 'Direct dependency aliases changed')
    manifest = dict(completed=False, source_commit=args.source_commit, compiled_source_commit=args.source_commit,
        build_kind='direct-rustc RCS-only EXP recipe API;91 unchanged frozen dependencies',
        source_root=str(root), source_sha256=actual, reviewed_api_commit=API_COMMIT,
        source_changes={path:dict(before=parent['source_sha256'][path],after=expected) for path,expected in API_SHA.items()},
        parent_runtime_sha256=PARENT_SHA, parent_runtime_source=PARENT_COMMIT,
        dependency_manifest_sha256=PARENT_SHA, dependency_reference_source=PARENT_COMMIT,
        dependency_tree_invariants=dependencies, direct_aliases=aliases, build_command=command,
        package_environment=package, compiler_environment=parent['compiler_environment'],
        compiler_environment_origin='Pending actual version/cfg comparison to hash-pinned parent logs',
        compiler_binary=dict(path=str(rustc),sha256=digest(rustc)), parent_compiler_logs=compiler_logs,
        libraries=frozen, no_cargo=True, no_dependency_rebuild=True, no_backend_change=True,
        rustflags=parent['rustflags'], cargo_build_jobs=4, workers=dict(native=4,rayon=4),
        address_space_cap_bytes=24 << 30, child_address_space_cap_bytes=(24 << 30)-(256 << 20),
        compiled_key_equivalence_checked=False, runner_sha256=digest(__file__), runs=[])
    save(output / 'runtime-manifest.json', manifest)
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 24 << 30))
    phases = [('compiler_version',[str(rustc),'--version','--verbose'],30,'compiler_version.log'),
        ('compiler_cfg',[str(rustc),'-C','target-cpu=native','--print','cfg'],30,'compiler_cfg.log'),
        ('build_root_library',command,args.timeout_seconds,None)]
    try:
        for phase, current, timeout, parent_log in phases:
            for relative, expected in actual.items():
                require(digest(root / relative) == expected, f'Build source changed after admission: {relative}')
            require(digest(rustc) == manifest['compiler_binary']['sha256'], 'Compiler binary changed')
            def started(pid):
                manifest['active'] = dict(phase=phase,pid=pid)
                save(output / 'runtime-manifest.json', manifest)
                print(json.dumps(dict(event='started',phase=phase,pid=pid)),flush=True)
            log_path = output / f'{phase}.log'
            with log_path.open('w') as log:
                status,rss = attached(current,log,root,environment,timeout,started)
            active = manifest.pop('active',None)
            manifest['runs'].append(dict(phase=phase,pid=active['pid'] if active else None,
                returncode=status,peak_rss_kib=rss,reaped=True,log_sha256=digest(log_path)))
            require(status == 0, f'{phase} failed; preserve logs and stop')
            if parent_log:
                require(digest(log_path) == COMPILER_LOG_SHA[parent_log], f'Actual compiler probe differs: {phase}')
            if phase == 'compiler_cfg':
                manifest['compiler_environment_origin'] = 'Actual rustc version/cfg byte-identical to hash-pinned parent logs'
                manifest['compiler_provenance_checked'] = True
            save(output / 'runtime-manifest.json', manifest)
        for record in frozen:
            require(digest(record['frozen']) == record['sha256'], 'Frozen dependency changed during build')
        new_rcs = dict(old_rcs, package_id=f'path+file://{root}#rcs@{package["CARGO_PKG_VERSION"]}',
            source=str(built),frozen=str(built),sha256=digest(built),bytes=built.stat().st_size)
        manifest['libraries'].append(new_rcs)
        require(len(manifest['libraries']) == 92, 'Fresh runtime population differs')
        manifest.update(completed=True,all_children_reaped=True)
    except BaseException as error:
        active = manifest.pop('active',None)
        if active: manifest['stopped_child'] = active
        manifest.update(completed=False,all_children_reaped=True,failure=repr(error))
        save(output / 'runtime-manifest.json', manifest)
        raise
    save(output / 'runtime-manifest.json', manifest)
    print(json.dumps(dict(completed=True,output=str(output),libraries=92,
        compiled_key_equivalence_checked=False,no_dependency_rebuild=True)),flush=True)


if __name__ == '__main__':
    main()
