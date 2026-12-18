#!/usr/bin/env python3
"""Rebuild only the reviewed RCS root library against its91 frozen dependencies."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import tomllib

REFERENCE = '6e76228a60c9d9e8301d9d367de0d2d4b3a33788'
FEATURES = ['axis-bench', 'bitz', 'default', 'prover', 'word-chiplets']
DEPENDENCY_PATHS = ['Cargo.toml', 'Cargo.lock', 'bitz', 'dsl-macros', 'witness-runtime']


def digest(path):
    with Path(path).open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def git(root, *args):
    return subprocess.check_output(['git', *args], cwd=root, text=True).strip()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(*_):
    raise KeyboardInterrupt


def run(command, log, root, env):
    child = subprocess.Popen(command, cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT,
                             start_new_session=True, preexec_fn=cap)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return child.returncode, usage.ru_maxrss
    except BaseException:
        term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        interrupt = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            try:
                os.killpg(child.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            finally:
                child.wait()
        finally:
            signal.signal(signal.SIGTERM, term)
            signal.signal(signal.SIGINT, interrupt)
        raise


def direct_dependencies(cargo, frozen):
    # Resolve only the exact accepted root features, not a Cargo dependency graph.
    enabled = set(FEATURES)
    todo = list(FEATURES)
    while todo:
        feature = todo.pop()
        for item in cargo['features'].get(feature, []):
            if item not in enabled:
                enabled.add(item)
                if item in cargo['features']:
                    todo.append(item)
    aliases = {}
    for alias, spec in cargo['dependencies'].items():
        spec = spec if isinstance(spec, dict) else {}
        if spec.get('optional') and f'dep:{alias}' not in enabled and alias not in enabled:
            continue
        target = spec.get('package', alias).replace('-', '_')
        candidates = [r for r in frozen if r['target'] == target]
        assert len(candidates) == 1, (alias, target, len(candidates))
        aliases[alias.replace('-', '_')] = candidates[0]
    return aliases


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--source-root', required=True, type=Path)
    p.add_argument('--source-commit', required=True)
    p.add_argument('--reference-manifest', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    root, output = args.source_root.resolve(), args.output.resolve()
    assert git(root, 'rev-parse', 'HEAD') == args.source_commit
    assert not git(root, 'status', '--porcelain', '--untracked-files=all', '--',
                   'src', *DEPENDENCY_PATHS), 'build sources/dependencies must be committed and clean'
    if output == root or root in output.parents:
        raise ValueError('Fresh runtime artifacts must stay outside the source checkout')
    output.mkdir(parents=True, exist_ok=False)
    runtime_dir = output / 'runtime'
    runtime_dir.mkdir()
    reference = json.loads(args.reference_manifest.read_text())
    assert reference.get('source_commit', reference.get('compiled_source_commit')) == REFERENCE
    assert len(reference['libraries']) == 92
    old_rcs = [r for r in reference['libraries'] if r['target'] == 'rcs']
    assert len(old_rcs) == 1 and sorted(old_rcs[0]['features']) == FEATURES
    invariant = {}
    for path in DEPENDENCY_PATHS:
        before = git(root, 'rev-parse', f'{REFERENCE}:{path}')
        current = git(root, 'rev-parse', f'HEAD:{path}')
        assert before == current, f'external dependency description/source changed: {path}'
        invariant[path] = current
    frozen = []
    for record in reference['libraries']:
        assert digest(record['frozen']) == record['sha256'], record['target']
        if record['target'] == 'rcs':
            continue
        new = dict(record)
        target = runtime_dir / Path(record['frozen']).name
        os.link(record['frozen'], target)  # No copy fallback or mutation of a frozen dependency.
        new['frozen'] = str(target)
        assert digest(target) == new['sha256']
        frozen.append(new)
    assert len(frozen) == 91
    cargo = tomllib.loads((root / 'Cargo.toml').read_text())
    package = cargo['package']
    aliases = direct_dependencies(cargo, frozen)
    version = package['version']
    numeric, _, pre = version.partition('-')
    major, minor, patch = numeric.split('.')
    package_env = dict(CARGO_MANIFEST_DIR=str(root), CARGO_MANIFEST_PATH=str(root / 'Cargo.toml'),
        CARGO_PKG_NAME=package['name'], CARGO_PKG_VERSION=version, CARGO_PKG_VERSION_MAJOR=major,
        CARGO_PKG_VERSION_MINOR=minor, CARGO_PKG_VERSION_PATCH=patch, CARGO_PKG_VERSION_PRE=pre,
        CARGO_PKG_AUTHORS=':'.join(package.get('authors', [])), CARGO_PKG_DESCRIPTION=package.get('description', ''),
        CARGO_PKG_HOMEPAGE=package.get('homepage', ''), CARGO_PKG_REPOSITORY=package.get('repository', ''),
        CARGO_PKG_LICENSE=package.get('license', ''), CARGO_PKG_LICENSE_FILE=package.get('license-file', ''),
        CARGO_PKG_README=package.get('readme', ''), CARGO_PKG_RUST_VERSION=package.get('rust-version', ''),
        CARGO_CRATE_NAME='rcs', CARGO_BUILD_JOBS='4', RAYON_NUM_THREADS='4',
        RUSTFLAGS='-C target-cpu=native', CARGO_ENCODED_RUSTFLAGS='-C\x1ftarget-cpu=native')
    env = dict(os.environ, **package_env)
    built = runtime_dir / f'librcs-{args.source_commit[:16]}.rlib'
    command = ['rustc', '--crate-name', 'rcs', '--crate-type=rlib', '--edition=2024',
               '-C', 'opt-level=3', '-C', 'target-cpu=native', '-C', 'codegen-units=1',
               '-C', 'lto=thin', '-C', f'metadata={args.source_commit[:16]}',
               str(root / 'src/lib.rs'), '-L', f'dependency={runtime_dir}', '-o', str(built)]
    for feature in FEATURES:
        command += ['--cfg', f'feature="{feature}"']
    for alias, record in sorted(aliases.items()):
        command += ['--extern', f"{alias}={record['frozen']}"]
    tracked_src = git(root, 'ls-files', '--', 'src').splitlines()
    manifest = dict(source_commit=args.source_commit, compiled_source_commit=args.source_commit,
        build_kind='direct-rustc root rlib only;91 exact frozen external dependencies', completed=False,
        no_cargo=True, no_dependency_rebuild=True, rustflags='-C target-cpu=native', cargo_build_jobs=4,
        dependency_reference_source=REFERENCE, dependency_manifest_sha256=digest(args.reference_manifest),
        dependency_tree_invariants=invariant, source_root=str(root), source_sha256={s:digest(root/s) for s in tracked_src},
        build_command=command, package_environment=package_env, direct_aliases={a:r['target'] for a,r in aliases.items()},
        libraries=frozen, workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        runner_sha256=digest(__file__), runs=[])
    jobs = [('compiler_version', ['rustc', '--version', '--verbose']),
            ('compiler_cfg', ['rustc', '-C', 'target-cpu=native', '--print', 'cfg']),
            ('build_root_library', command)]
    for phase, cmd in jobs:
        with (output / f'{phase}.log').open('w') as log:
            status, rss = run(cmd, log, root, env)
        manifest['runs'].append(dict(phase=phase, returncode=status, peak_rss_kib=rss))
        (output / 'runtime-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if status:
            raise RuntimeError((output / f'{phase}.log').read_text())
        if phase == 'compiler_cfg':
            target_features = sorted(line.split('"')[1] for line in (output / 'compiler_cfg.log').read_text().splitlines()
                                     if line.partition('=')[0].strip() == 'target_feature')
            assert 'pclmulqdq' in target_features
            manifest['compiler_environment_origin'] = 'direct rustc --print cfg, legacy consumer field names'
            manifest['compiler_environment'] = dict(EVM_PROOF_CARGO_CFG_TARGET_FEATURE=','.join(target_features),
                EVM_PROOF_CARGO_ENCODED_RUSTFLAGS=package_env['CARGO_ENCODED_RUSTFLAGS'])
    new_rcs = dict(old_rcs[0], package_id=f'path+file://{root}#rcs@{version}',
                   source=str(built), frozen=str(built), sha256=digest(built), bytes=built.stat().st_size)
    manifest['libraries'].append(new_rcs)
    assert len(manifest['libraries']) == 92
    manifest['completed'] = True
    (output / 'runtime-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output), source=args.source_commit,
                         libraries=92, dependency_rebuild=False)))


if __name__ == '__main__':
    main()
