#!/usr/bin/env python3
"""Freeze actual Cargo artifacts and run checked local arithmetic comparisons.

Build first, without changing the production proof code:
  RUSTFLAGS='-C target-cpu=native' CARGO_BUILD_JOBS=4 cargo build --release --manifest-path \
    tools/evm-message-proof/Cargo.toml --bin local-quadratic-compare \
    --features experimental-word-chiplets --message-format=json > build.jsonl
Then run this script with that JSON path and a fresh output directory.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


def sha(path):
    h = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('cargo_json', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--count', type=int, default=1 << 20)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    runtime = args.output / 'runtime'
    runtime.mkdir()
    libraries = []
    executable = None
    compiler_environment = {}
    for line in args.cargo_json.read_text().splitlines():
        item = json.loads(line)
        if item.get('reason') == 'build-script-executed' and 'evm-message-proof' in item.get('package_id', ''):
            compiler_environment.update(item.get('env', []))
        if item.get('reason') != 'compiler-artifact':
            continue
        if item['target']['name'] == 'local-quadratic-compare':
            executable = Path(item['executable'])
        for filename in item['filenames']:
            source = Path(filename)
            if source.suffix not in {'.rlib', '.so'}:
                continue
            target = runtime / source.name
            shutil.copy2(source, target)
            libraries.append({'target': item['target']['name'], 'package_id': item['package_id'],
                              'features': item['features'], 'source': str(source),
                              'frozen': str(target), 'sha256': sha(target), 'bytes': target.stat().st_size})
    assert executable is not None
    assert 'target-cpu=native' in compiler_environment.get('EVM_PROOF_CARGO_ENCODED_RUSTFLAGS', '').split('\x1f')
    assert 'pclmulqdq' in compiler_environment.get('EVM_PROOF_CARGO_CFG_TARGET_FEATURE', '').split(',')
    binary = args.output / executable.name
    shutil.copy2(executable, binary)
    shutil.copy2(args.cargo_json, args.output / 'cargo-build.jsonl')
    root = Path(__file__).resolve().parents[2]
    source_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
    manifest = {'source_commit': source_commit, 'cargo_artifact_json_sha256': sha(args.cargo_json),
                'executable': str(binary), 'executable_sha256': sha(binary), 'libraries': libraries,
                'compiler_environment': compiler_environment,
                'workers': {'native': 4, 'rayon': 4}, 'allocator': 'System',
                'command': [str(binary), str(args.output / 'measured'), str(args.count)],
                'environment': {'RAYON_NUM_THREADS': '4'},
                'scope': 'conditional local FS proof with known-data endpoint; no commitment/transport/PCS'}
    (args.output / 'runtime-manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    env = dict(os.environ, RAYON_NUM_THREADS='4')
    for name, count in [('smoke', 256), ('measured', args.count)]:
        command = [str(binary), str(args.output / name), str(count)]
        with (args.output / f'{name}.stdout').open('w') as stdout, (args.output / f'{name}.stderr').open('w') as stderr:
            subprocess.run(command, env=env, stdout=stdout, stderr=stderr, check=True)
    files = []
    for name in ['smoke', 'measured']:
        for path in sorted((args.output / name).rglob('*')):
            if path.is_file():
                files.append({'path': str(path.relative_to(args.output)), 'sha256': sha(path), 'bytes': path.stat().st_size})
    (args.output / 'files.json').write_text(json.dumps(files, indent=2) + '\n')


if __name__ == '__main__':
    main()
