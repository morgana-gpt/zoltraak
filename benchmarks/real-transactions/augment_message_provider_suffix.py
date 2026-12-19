#!/usr/bin/env python3
"""Serial data-only augmentation of unstarted providers 25..29; retain 0..24.

No execution, witness, proof, resource histories or program key is produced.
Existing strict P/Q reconstruction remains the only node-data producer.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARTIFACTS = Path('/home/codex/work/evm-message-proof-artifacts').resolve()
BASE_REPORT_SHA = '42453568efa19ab9b8e26f8af274b0d99dc1ed920497f20ff4ab2204e28f2bd0'
PRODUCER_SHA = '5cd0a5d3eccd85e465a3031b73815945657df9ac783d2b42ebe0001bfa4d28fa'
BOUNDED_SHA = '4897ec89880f890c255b124c12b090f9ab09ecb40b96e4657ba4f5f22dee99c1'


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pin(path, expected=None):
    path = Path(path).resolve()
    with path.open('rb') as stream:
        actual = hashlib.file_digest(stream, 'sha256').hexdigest()
    require(expected is None or actual == expected, f'hash mismatch: {path}')
    return dict(path=str(path), sha256=actual, bytes=path.stat().st_size)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base-report', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    base_pin = pin(args.base_report, BASE_REPORT_SHA)
    base = json.loads(args.base_report.read_bytes())
    require(base['status'] == 'passed' and base['all_children_reaped'] is True
        and len(base['completed']) == base['messages'] == 30, 'exact complete original batch')
    sources = {}
    for name, record in base['identity']['source_files'].items():
        sources[name] = pin(HERE/name, PRODUCER_SHA if name == 'message_trie_inputs.py' else record['sha256'])
    pin(HERE/'verify_message_batch_run.py', BOUNDED_SHA)
    import verify_message_batch_run as bounded
    out = args.output.resolve()
    require(ARTIFACTS in out.parents and not out.exists(), 'fresh HDD output required')
    out.mkdir()
    (out/'logs').mkdir()
    cap, reserve = 4 << 30, 512 << 20
    resource.setrlimit(resource.RLIMIT_AS, (reserve, cap + reserve))
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, bounded.cancel)
    report = copy.deepcopy(base)
    report.update(status='running', completed=copy.deepcopy(base['completed'][:25]), runs=[],
        scope=__doc__, all_children_reaped=False, identity=dict(
            source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
            controller=pin(__file__), source_files=sources, original_batch=base_pin),
        augmentation=dict(retained_indices=list(range(25)), augmented_indices=list(range(25, 30)),
            policy='selected_paths_plus_updater_generated_hashes_v1', new_node_export_field='node_export'),
        child_address_space_cap_bytes=cap, concurrent_children=1)
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE='1', RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4')
    try:
        for index in range(25, 30):
            for record in sources.values():
                pin(record['path'], record['sha256'])
            original = base['completed'][index]
            require(original['transaction_index'] == index, 'original batch order')
            pin(original['manifest']['path'], original['manifest']['sha256'])
            old_pin = pin(original['data']['path'], original['data']['sha256'])
            previous = json.loads(Path(old_pin['path']).read_bytes())
            inputs = previous['provenance']
            target = out/f'transaction-{index:02}'
            command = [sys.executable, str(HERE/'message_trie_inputs.py'), '--transaction-index', str(index)]
            for name in ('bundle', 'facts', 'phases', 'delta', 'resources', 'trace'):
                pin(inputs[name]['path'], inputs[name]['sha256'])
                command.extend(['--'+name, inputs[name]['path']])
            command.extend(['--prefix-deltas-dir', str(Path(inputs['delta']['path']).parent),
                '--augment-from', old_pin['path'], '--augment-from-sha256', old_pin['sha256'], '--output', str(target)])
            bounded.run(command, out/'logs'/f'augment-{index:02}.log', 180, cap, env,
                report, out, f'data_provider_augmentation_{index:02}')
            metadata_path = target/'manifest.json'
            metadata = json.loads(metadata_path.read_bytes())
            data_path = target/f'message-trie-inputs-{index:02}.json'
            data_pin = pin(data_path, metadata['output_sha256'])
            current = json.loads(data_path.read_bytes())
            require(metadata['inputs'] == current['provenance'] == previous['provenance'], 'unchanged input provenance')
            ignored = {'nodes', 'source_commit', 'helper_sha256', 'node_export'}
            require({k:v for k,v in current.items() if k not in ignored}
                == {k:v for k,v in previous.items() if k not in ignored}, 'changed provider semantic field')
            require(all(current['nodes'].get(k) == v for k,v in previous['nodes'].items()), 'changed/removed original node')
            require(current['node_export']['augmentation_base']['sha256'] == old_pin['sha256'], 'augmentation base binding')
            item = copy.deepcopy(original)
            item.update(manifest=pin(metadata_path), data=data_pin, path_preimages=len(current['nodes']))
            report['completed'].append(item)
            bounded.atomic_json(out/'batch-report.json', report)
            print(json.dumps(dict(event='provider_augmented', transaction_index=index,
                added_nodes=len(current['nodes'])-len(previous['nodes']), data=data_pin)), flush=True)
        require(report['completed'][:25] == base['completed'][:25], 'retained record identity')
        report.update(status='passed', all_children_reaped=True)
    except BaseException as error:
        report['failure'] = dict(type=type(error).__name__, message=str(error))
        raise
    finally:
        report.pop('active', None)
        report['all_children_reaped'] = True
        bounded.atomic_json(out/'batch-report.json', report)
    print(json.dumps(dict(event='done', batch_report=pin(out/'batch-report.json'))), flush=True)


if __name__ == '__main__':
    main()
