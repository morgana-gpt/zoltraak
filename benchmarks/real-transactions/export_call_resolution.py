#!/usr/bin/env python3
"""Fresh Lean export and checked single-component overlay for empty-code properties."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess

from tx29_message_run import ROOT, SOURCE_SHA, digest, interrupted, run


def array_records(path):
    """Decode one top-level circuit at a time, preserving every original record."""
    decoder = json.JSONDecoder()
    with path.open() as source:
        buffer = source.read(1 << 20).lstrip()
        assert buffer.startswith('[')
        buffer = buffer[1:]
        first = True
        while True:
            buffer = buffer.lstrip()
            while not buffer:
                chunk = source.read(1 << 20)
                assert chunk, 'unterminated circuit array'
                buffer = chunk.lstrip()
            if buffer.startswith(']'):
                assert not buffer[1:].strip() and not source.read().strip()
                return
            if not first:
                assert buffer.startswith(','), 'missing circuit separator'
                buffer = buffer[1:].lstrip()
            while True:
                try:
                    record, end = decoder.raw_decode(buffer)
                    break
                except json.JSONDecodeError:
                    chunk = source.read(1 << 20)
                    assert chunk, 'incomplete circuit JSON record'
                    buffer += chunk
            yield record, buffer[:end]
            buffer = buffer[end:]
            first = False


def closure(package, module, visiting, ordered):
    if module in ordered:
        return
    assert module not in visiting, 'cyclic local Lean imports'
    visiting.add(module)
    path = package / (module.replace('.', '/') + '.lean')
    for line in path.read_text().splitlines():
        if line.startswith('import '):
            for dependency in line.split()[1:]:
                if dependency.startswith('ZkEvm.') or dependency == 'ZkEvm':
                    closure(package, dependency, visiting, ordered)
    visiting.remove(module)
    ordered.append(module)


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    assert digest(args.base) == SOURCE_SHA
    package = ROOT / 'ZoltraakEVM'
    version = subprocess.check_output(['lean', '--version'], cwd=package, text=True).strip()
    assert 'version 4.36.0,' in version
    modules = []
    closure(package, 'ZkEvm.Circuit.CallResolution', set(), modules)
    output.mkdir(parents=True)
    library = output / 'lib'
    library.mkdir()
    os.environ['LEAN_PATH'] = str(library)
    original_cwd = Path.cwd()
    os.chdir(package)
    manifest = dict(schema_version=1, scope=__doc__, completed=False,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
        lean_version=version, base_sha256=SOURCE_SHA, base_path=str(args.base.resolve()),
        source_sha256={str((package / (m.replace('.', '/') + '.lean')).relative_to(ROOT)):
            digest(package / (m.replace('.', '/') + '.lean')) for m in modules},
        export_sha256=digest(package / 'ExportCallResolution.lean'), runner_sha256=digest(__file__),
        imported_compiled_cache=False, workers=4, address_space_cap_bytes=24 << 30, runs=[])
    commands = []
    for module in modules:
        source = Path(module.replace('.', '/') + '.lean')
        destination = library / source.with_suffix('.olean')
        destination.parent.mkdir(parents=True, exist_ok=True)
        commands.append((module, ['lean', '-j4', '-R', '.', '-o', str(destination), str(source)]))
    focused = output / 'call-resolution-components.json'
    commands.append(('export', ['lean', '-j4', '--run', 'ExportCallResolution.lean', str(focused)]))
    try:
        for index, (phase, command) in enumerate(commands):
            with (output / f'{index:03}-{phase}.log').open('w') as log:
                code, rss = run(command, log)
            manifest['runs'].append(dict(phase=phase, command=command, returncode=code, peak_rss_kib=rss))
            (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
            assert code == 0, f'{phase} failed; see bounded compile log'
        replacements = {record['name']: record for record in json.loads(focused.read_bytes())}
        assert set(replacements) == {'call_resolve_target', 'call_resolve_delegate'}
        seen, changed = set(), []
        result = output / 'empty-property-circuits.json'
        with result.open('w') as target:
            target.write('[')
            count = 0
            for record, raw in array_records(args.base):
                if count:
                    target.write(',')
                name = record['name']
                if name in replacements:
                    seen.add(name)
                    new = replacements[name]
                    for key in ['zeroInputs', 'zeroOutputs', 'sends', 'receives', 'calls', 'returns']:
                        assert record.get(key) == new.get(key), (name, key)
                    assert record['circuit']['inputBits'] == new['circuit']['inputBits']
                    assert len(record['circuit']['outputs']) == len(new['circuit']['outputs'])
                    if record != new:
                        changed.append(dict(id=count, name=name))
                        assert name == 'call_resolve_target'
                        raw = json.dumps(new, separators=(',', ':'))
                target.write(raw)
                count += 1
            target.write(']\n')
        assert count == 855 and seen == set(replacements)
        assert len(changed) == 1 and changed[0]['name'] == 'call_resolve_target'
        manifest.update(completed=True, raw_components=count, changed_components=changed,
            same_names_order_and_abi=True, unchanged_records_preserved_verbatim=True,
            focused_sha256=digest(focused), output_sha256=digest(result), output_path=str(result),
            semantic_replay_pending=True)
    finally:
        os.chdir(original_cwd)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(result), sha256=manifest['output_sha256'],
                          semantic_replay_pending=True)))


if __name__ == '__main__':
    main()
