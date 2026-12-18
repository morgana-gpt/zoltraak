#!/usr/bin/env python3
"""Prepare identical 397-covered/18-inactive source slots and raw frames."""
import argparse
import csv
import hashlib
import io
import json
from pathlib import Path
import subprocess

CATALOGUE_SHA = '9f706f85cdbbb9281ca1eb1ab7007d1d9725451318582121b86308572e117bb5'
INVENTORY_COMMIT = 'c67c0abe40026a778d02544411d13f06281e5b55'
INVENTORY_PATH = 'benchmarks/word-chiplets/cold-row-inventory-415.csv'
INVENTORY_SHA = 'cbe6a5b092c6682697781136f1804408a125185153930311c44079f8644fa8ba'
CONTEXT_BASE = 0xc4d5e6013278ab9f
MASK = (1 << 64) - 1


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':')).encode()


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def expr(name):
    return dict(constant=0, terms=[dict(coefficient=1, register=name)])


def stub(source):
    alias = source.get('callable')
    a = 0 if alias is None else len(alias['arguments'])
    r = len(source.get('returns', [])) if alias is not None else 0
    names = [f'inactive_argument_{i}' for i in range(a)] + [f'inactive_result_{i}' for i in range(r)]
    if not names:
        names = ['inactive_backing_word']
    return dict(schemaVersion=2, name=source['name'],
        inputs=[dict(name=name, role='Unvisited interface-only declaration; count zero and no frame') for name in names],
        instructions=[], assertions=[], outputs=[], sends=[], receives=[], calls=[],
        callable=None if alias is None else dict(name=alias['name'], arguments=[expr(n) for n in names[:a]]),
        returns=[expr(n) for n in names[a:a+r]])


def dense_word(component, word):
    x = ((component * 0x9e3779b97f4a7c15) & MASK) ^ word ^ 0xb5297a4d83f26c91
    x = ((x ^ (x >> 30)) * 0xbf58476d1ce4e5b9) & MASK
    x = ((x ^ (x >> 27)) * 0x94d049bb133111eb) & MASK
    return x ^ (x >> 31)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalogue', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    if output == root or root in output.parents:
        raise ValueError('Generated fixtures remain outside Git')
    output.mkdir(parents=True, exist_ok=False)
    raw = args.catalogue.read_bytes()
    assert sha(raw) == CATALOGUE_SHA
    original = json.loads(raw)
    inventory_raw = subprocess.check_output(['git', 'show', f'{INVENTORY_COMMIT}:{INVENTORY_PATH}'], cwd=root)
    assert sha(inventory_raw) == INVENTORY_SHA
    inventory = list(csv.DictReader(io.StringIO(inventory_raw.decode())))
    assert len(original) == len(inventory) == 415
    prepared, counts, coverage = [], [], []
    for i, (source, row) in enumerate(zip(original, inventory)):
        assert int(row['index_in_input_catalogue']) == i and row['name'] == source['name']
        active = row['status'] == 'ordinary_stock_relation'
        replacement = source if active else stub(source)
        if active:
            assert canonical(replacement) == canonical(source)
        elif source.get('callable'):
            assert replacement['callable']['name'] == source['callable']['name']
            assert len(replacement['callable']['arguments']) == len(source['callable']['arguments'])
            assert len(replacement['returns']) == len(source['returns'])
        prepared.append(replacement)
        counts.append(int(active))
        coverage.append(dict(id=i, name=source['name'], count=int(active),
            original_canonical_sha256=sha(canonical(source)), prepared_canonical_sha256=sha(canonical(replacement)),
            source_words=int(row['source_words']) if active else len(replacement['inputs']),
            disposition='unchanged_covered_body' if active else 'inactive_interface_only'))
    assert sum(counts) == 397 and counts.count(0) == 18
    assert original[79]['name'] == 'shared_fault' and counts[79] == 1
    assert int(inventory[79]['actual_ragged_boolean_rows']) == int(inventory[79]['native_field_rows']) == 0
    prepared_path = output / 'prepared-sources.json'
    prepared_path.write_bytes(canonical(prepared) + b'\n')
    patterns = []
    for dense in [False, True]:
        name = 'deterministic_dense_ordinary' if dense else 'zero_ordinary'
        frames = [[[dense_word(i,w) if dense else 0 for w in range(item['source_words'])]]
                  if item['count'] else [] for i,item in enumerate(coverage)]
        frames[79][0][0] = CONTEXT_BASE
        path = output / f'{name}.frames.json'
        path.write_bytes(canonical(frames) + b'\n')
        assert all(len(frame) == count for frame,count in zip(frames, counts))
        patterns.append(dict(name=name, frames_path=str(path), sha256=sha(path.read_bytes())))
    request = dict(schemaVersion=1, original_catalogue=dict(path=str(args.catalogue.resolve()),sha256=CATALOGUE_SHA),
        prepared_source=dict(path=str(prepared_path),sha256=sha(prepared_path.read_bytes())), counts=counts,
        inactive_indices=[i for i,c in enumerate(counts) if not c], context=dict(component=79,column=0,base=CONTEXT_BASE),
        patterns=patterns, empty_boundary=True)
    (output/'request.json').write_bytes(canonical(request)+b'\n')
    (output/'coverage.json').write_text(json.dumps(dict(inventory_commit=INVENTORY_COMMIT,
        inventory_csv_sha256=INVENTORY_SHA, catalogue_sha256=CATALOGUE_SHA, covered=397,inactive=18,
        all_33_ordinary_no_caller_helpers_are_included=True, sources=coverage),indent=2)+'\n')
    print(json.dumps(dict(request=str(output/'request.json'),covered=397,inactive=18)))


if __name__ == '__main__':
    main()
