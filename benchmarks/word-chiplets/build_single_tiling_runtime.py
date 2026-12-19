#!/usr/bin/env python3
"""Build the reviewed additive word backend against the frozen Rs64 dependencies.

This is a compiler gate, not proof acceptance or a backend performance claim.
Only the reviewed source leaf may change the RCS source tree. Existing proof
formats and the new raw-word endpoint require separate functional gates.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')
BASE_COMMIT = '81e072a7e9abe54914db83d5b2630ebab5dba04e'
PARENT_COMMIT = 'a2f4acc32abbbd20f17b0a5a070c1062bb5736a4'
PARENT_SHA = '7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9'
PROCESS_HELPER_SHA = '9d5bc61112322e9d6158b9427d0ea73660d520d8080aff1691c1e1185ffb9caa'
ALLOWED_SOURCE_PATHS = frozenset((
    'src/dsl/word.rs', 'src/dsl/word/single_local.rs',
    'src/dsl/word/single_tiling.rs', 'src/verifier/raw_single.rs',
    'src/verifier/execution.rs', 'src/verifier/mod.rs',
    'src/verifier/quadratic.rs', 'src/verifier/prover/mod.rs',
    'src/verifier/prover/open.rs', 'src/verifier/prover/raw_single.rs',
    'src/verifier/prover/tiles.rs',
))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def git(*arguments, binary=False):
    value = subprocess.check_output(['git', *arguments], cwd=ROOT, timeout=20)
    return value if binary else value.decode().strip()


def save(path, value):
    temporary = path.with_suffix(path.suffix + '.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    temporary.replace(path)


def cancelled(*_):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--parent-runtime-manifest', required=True, type=Path)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--reviewed-source-commit', required=True)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--timeout-seconds', type=int, default=1200)
    args = parser.parse_args()
    for signum in (signal.SIGTERM, signal.SIGINT):
        signal.signal(signum, cancelled)
    require(1 <= args.timeout_seconds <= 1800, 'Bounded compile deadline required')
    for value in (args.source_commit, args.reviewed_source_commit):
        require(len(value) == 40 and all(c in '0123456789abcdef' for c in value),
            'Full source commit required')
    require(git('rev-parse', 'HEAD') == args.source_commit, 'Build HEAD differs')
    require(digest(args.parent_runtime_manifest) == PARENT_SHA, 'Parent runtime differs')
    parent = json.loads(args.parent_runtime_manifest.read_bytes())
    require(parent['completed'] and parent['all_children_reaped']
        and parent['compiled_source_commit'] == PARENT_COMMIT
        and len(parent['libraries']) == 92, 'Parent runtime identity differs')
    changed = set(git('diff', '--name-only', BASE_COMMIT,
        args.reviewed_source_commit, '--', 'src').splitlines())
    require(changed and changed <= ALLOWED_SOURCE_PATHS,
        'Reviewed integration changed an unrelated source file')
    expected = dict(parent['source_sha256'])
    for relative in changed:
        raw = git('show', f'{args.reviewed_source_commit}:{relative}', binary=True)
        expected[relative] = hashlib.sha256(raw).hexdigest()
    require(set(git('ls-files', '--', 'src').splitlines()) == set(expected),
        'Current source file inventory differs from reviewed integration')
    require(not git('status', '--porcelain', '--untracked-files=all', '--',
        'src', *parent['dependency_tree_invariants']), 'Build inputs must be clean')
    for relative, wanted in expected.items():
        require(digest(ROOT / relative) == wanted, f'Source differs: {relative}')
    dependencies = {}
    for relative, wanted in parent['dependency_tree_invariants'].items():
        dependencies[relative] = git('rev-parse', f'HEAD:{relative}')
        require(dependencies[relative] == wanted, f'Dependency tree differs: {relative}')

    helper_path = ROOT / 'benchmarks/real-transactions/build_exp_message_runtime.py'
    require(digest(helper_path) == PROCESS_HELPER_SHA, 'Attached-process helper differs')
    sys.path.insert(0, str(helper_path.parent))
    import build_exp_message_runtime as processes
    rustc = Path(parent['compiler_binary']['path']).resolve()
    require(digest(rustc) == parent['compiler_binary']['sha256'], 'Compiler binary differs')
    parent_directory = args.parent_runtime_manifest.resolve().parent
    for name, wanted in processes.COMPILER_LOG_SHA.items():
        require(digest(parent_directory / name) == wanted, 'Parent compiler probe differs')
    old_rcs = [record for record in parent['libraries'] if record['target'] == 'rcs']
    require(len(old_rcs) == 1, 'Unique parent RCS library required')
    old_rcs = old_rcs[0]
    output = args.output.resolve()
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'Fresh HDD output required')
    output.mkdir(parents=True)
    runtime = output / 'runtime'
    runtime.mkdir()
    libraries, substitutions = [], {}
    for record in parent['libraries']:
        require(digest(record['frozen']) == record['sha256'], 'Frozen library differs')
        if record['target'] == 'rcs':
            continue
        destination = runtime / Path(record['frozen']).name
        os.link(record['frozen'], destination)
        require(digest(destination) == record['sha256'], 'Hardlinked dependency differs')
        libraries.append(dict(record, frozen=str(destination)))
        substitutions[record['frozen']] = str(destination)
    require(len(libraries) == 91, 'Require exactly the frozen 91 dependencies')
    package = dict(parent['package_environment'])
    package.update(CARGO_MANIFEST_DIR=str(ROOT), CARGO_MANIFEST_PATH=str(ROOT / 'Cargo.toml'))
    require(package['CARGO_BUILD_JOBS'] == package['RAYON_NUM_THREADS'] == '4',
        'Frozen worker configuration differs')
    environment = dict(os.environ, **package, OMP_NUM_THREADS='4')
    built = runtime / f'librcs-{args.source_commit[:16]}.rlib'
    command = list(parent['build_command'])
    require(command[0] == str(rustc), 'Parent compiler command differs')
    replacements = {
        str(Path(parent['source_root']) / 'src/lib.rs'): str(ROOT / 'src/lib.rs'),
        f'dependency={Path(old_rcs["frozen"]).parent}': f'dependency={runtime}',
        f'metadata={PARENT_COMMIT[:16]}': f'metadata={args.source_commit[:16]}',
    }
    for previous, current in replacements.items():
        require(command.count(previous) == 1, 'Parent source/search/metadata argument differs')
        command[command.index(previous)] = current
    command[command.index('-o') + 1] = str(built)
    aliases = {}
    original = {record['frozen']: record for record in parent['libraries'] if record['target'] != 'rcs'}
    for index, argument in enumerate(command):
        if argument == '--extern':
            alias, previous = command[index + 1].split('=', 1)
            require(previous in substitutions and alias not in aliases, 'Direct dependency differs')
            aliases[alias] = original[previous]['target']
            command[index + 1] = f'{alias}={substitutions[previous]}'
    require(aliases == parent['direct_aliases'], 'Direct aliases differ')
    manifest = dict(completed=False, source_commit=args.source_commit,
        compiled_source_commit=args.source_commit, reviewed_source_commit=args.reviewed_source_commit,
        source_root=str(ROOT), source_sha256=expected,
        changed_sources=sorted(changed), dependency_tree_invariants=dependencies,
        parent_runtime_sha256=PARENT_SHA, parent_runtime_source=PARENT_COMMIT,
        build_kind='Experimental additive word single-tiling backend; RCS-only build',
        build_command=command, direct_aliases=aliases, libraries=libraries,
        package_environment=package, compiler_environment=parent['compiler_environment'],
        compiler_binary=parent['compiler_binary'], runner_sha256=digest(__file__),
        process_helper_sha256=PROCESS_HELPER_SHA, no_cargo=True,
        no_dependency_rebuild=True, existing_backend_interoperability_checked=False,
        raw_word_functional_gate_passed=False, workers=4,
        address_space_cap_bytes=24 << 30,
        child_address_space_cap_bytes=(24 << 30) - (256 << 20), runs=[])
    report = output / 'runtime-manifest.json'
    save(report, manifest)
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 24 << 30))
    phases = [('compiler_version', [str(rustc), '--version', '--verbose'], 30, 'compiler_version.log'),
        ('compiler_cfg', [str(rustc), '-C', 'target-cpu=native', '--print', 'cfg'], 30, 'compiler_cfg.log'),
        ('build_root_library', command, args.timeout_seconds, None)]
    try:
        for phase, current, timeout, probe in phases:
            for relative, wanted in expected.items():
                require(digest(ROOT / relative) == wanted, f'Source changed during build: {relative}')
            def started(pid):
                manifest['active'] = dict(phase=phase, pid=pid)
                save(report, manifest)
                print(json.dumps(dict(event='started', phase=phase, pid=pid)), flush=True)
            log = output / f'{phase}.log'
            with log.open('w') as stream:
                status, rss = processes.attached(current, stream, ROOT, environment, timeout, started)
            active = manifest.pop('active', None)
            manifest['runs'].append(dict(phase=phase, pid=active['pid'] if active else None,
                returncode=status, peak_rss_kib=rss, reaped=True, log_sha256=digest(log)))
            require(status == 0, f'{phase} failed; retain logs and stop')
            if probe:
                require(digest(log) == processes.COMPILER_LOG_SHA[probe], 'Actual compiler probe differs')
            if phase == 'compiler_cfg':
                manifest['compiler_provenance_checked'] = True
            save(report, manifest)
        for record in libraries:
            require(digest(record['frozen']) == record['sha256'], 'Frozen dependency changed during build')
        manifest['libraries'].append(dict(old_rcs, frozen=str(built), source=str(built),
            package_id=f'path+file://{ROOT}#rcs@{package["CARGO_PKG_VERSION"]}',
            sha256=digest(built), bytes=built.stat().st_size))
        manifest.update(completed=True, all_children_reaped=True)
    except BaseException as error:
        active = manifest.pop('active', None)
        if active:
            manifest['stopped_child'] = active
        manifest.update(completed=False, all_children_reaped=True, failure=repr(error))
        save(report, manifest)
        raise
    save(report, manifest)
    print(json.dumps(dict(event='compiled', runtime_manifest=str(report),
        raw_word_functional_gate_passed=False, existing_backend_interoperability_checked=False)), flush=True)


if __name__ == '__main__':
    main()
