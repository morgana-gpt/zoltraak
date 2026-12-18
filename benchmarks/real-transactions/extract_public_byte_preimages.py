#!/usr/bin/env python3
"""Candidate-only historical public bytes; no EVM/proof/accounting authority.

Copy ONLY log/output bytes and transaction identities from the pinned host
files. Compare hashes with selected retained typed witnesses, not a proof.
No native library, subprocess, interpreter, fee/delta or receipt parser runs.
"""
import argparse
import hashlib
import json
from pathlib import Path
import resource
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARTIFACTS = Path('/home/codex/work/evm-message-proof-artifacts').resolve()
BUNDLE_SHA = '93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad'
SUMMARY_SHA = 'e660b2449bb644be0b3328351d0623bf1134c5ca2f84d4a43b9f60331fe957d1'
SOURCE_SHA = 'b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322'
WORKER_SHA = 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff'
RUNTIME_SHA = '7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9'
PINS = {
    'benchmarks/real-transactions/outer_public_bytes.py': 'dca5b64d7c5546f965dade4c829dabfd81cf2e3ab500ff4bdda77d595d15e6ef',
    'benchmarks/real-transactions/eth_encoding.py': '4063f0b818d6bb61ff6f491e45ddc55c5f51a9cb281d5b25e8c89196d3760166',
    'benchmarks/word-chiplets/sha3-replay/make-fixtures.py': '3fa91198adf39e2711447c9638ae0e761da32b4144b5d8abbac9b32aa646e00c',
}


def require(condition, label):
    if not condition:
        raise ValueError(label)


def info(path, expected=None):
    path = path.resolve()
    with path.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    require(expected is None or digest == expected, f'input hash: {path}')
    return dict(path=str(path), sha256=digest, bytes=path.stat().st_size)


def read_json(path, maximum, expected=None):
    require(path.stat().st_size <= maximum, f'bounded JSON: {path}')
    raw = path.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    require(expected is None or digest == expected, f'JSON hash: {path}')
    return json.loads(raw), dict(path=str(path.resolve()), sha256=digest, bytes=len(raw)), raw


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + '\n')
    return info(path)


def canonical_hex(value, encoding, public, size=None):
    return '0x' + public.bytes_hex(value, encoding, size).hex()


def compare_claim(candidate, claim, encoding, public):
    """Only byte/hash/address/topic equality; never read status or gas."""
    expected = claim['expected']
    summary, events = expected['summary'], expected['events']
    require(isinstance(events, list) and len(events) == len(candidate['logs'])
            == public.uint(summary['log_count'], 32, 'log count'), 'claim log count')
    output = public.bytes_hex(candidate['output'], encoding)
    require(len(output) == public.uint(summary['output_size'], 64, 'output size')
            and encoding.keccak(output) == public.fixed_limbs(summary['output_hash'], 32),
            'claim output bytes/hash')
    data_bytes = 0
    for ordinal, (event, log) in enumerate(zip(events, candidate['logs'])):
        require(log['index'] == ordinal == public.uint(event['index'], 32, 'log index'),
                'claim ordered log index')
        require(public.bytes_hex(log['address'], encoding, 20)
                == public.fixed_limbs(event['address'], 20), 'claim log address')
        count = public.uint(event['topic_count'], 64, 'topic count')
        require(count <= 4 and len(log['topics']) == count
                and isinstance(event['topics'], list) and len(event['topics']) == 4,
                'claim topic dimensions')
        topics = [public.fixed_limbs(t, 32) for t in event['topics']]
        require([public.bytes_hex(t, encoding, 32) for t in log['topics']] == topics[:count]
                and all(t == bytes(32) for t in topics[count:]), 'claim topic bytes/padding')
        data = public.bytes_hex(log['data'], encoding)
        require(len(data) == public.uint(event['data_length'], 64, 'data length')
                and encoding.keccak(data) == public.fixed_limbs(event['data_hash'], 32),
                'claim log data bytes/hash')
        data_bytes += len(data)
    return dict(index=candidate['index'], transaction_hash=candidate['transaction_hash'],
                matched_log_preimages=len(events), matched_log_data_bytes=data_bytes,
                matched_output_bytes=len(output), byte_fields_match=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--host-dir', type=Path, required=True)
    parser.add_argument('--claims-manifest', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--source-commit', required=True)
    args = parser.parse_args()
    resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))
    require(len(args.source_commit) == 40 and all(c in '0123456789abcdef'
            for c in args.source_commit), 'recorded source commit syntax')
    out = args.output.resolve()
    require(ARTIFACTS in out.parents and not out.exists(), 'fresh HDD artifact directory')
    sources = {name: info(ROOT/name, expected) for name, expected in PINS.items()}
    sources['extractor'] = info(Path(__file__))
    import eth_encoding as encoding
    import outer_public_bytes as public

    bundle, bundle_info, _ = read_json(args.bundle, 32 << 20, BUNDLE_SHA)
    summary, summary_info, _ = read_json(HERE/'rsp-host-replay-v1/summary.json', 1 << 20, SUMMARY_SHA)
    manifest, manifest_info, manifest_raw = read_json(args.claims_manifest, 4 << 20)
    require(manifest['source']['sha256'] == SOURCE_SHA and
            manifest['appended_worker']['sha256'] == WORKER_SHA and
            manifest['runtime_manifest']['sha256'] == RUNTIME_SHA, 'fixed WG input identities')
    # Only hash these files. No RCS compilation or runtime-library loading.
    wg_inputs = {name: info(Path(manifest[name]['path']), expected) for name, expected in
                 [('source', SOURCE_SHA), ('appended_worker', WORKER_SHA), ('runtime_manifest', RUNTIME_SHA)]}
    txs = bundle['block']['transactions']
    require(len(txs) == 30 and len(summary['transaction_files']) == 30, 'exact pinned host coverage')
    out.mkdir()
    (out/'claim-manifest-snapshot.json').write_bytes(manifest_raw)
    manifest_info = dict(info(out/'claim-manifest-snapshot.json'),
                         original_source_path=str(args.claims_manifest.resolve()))
    candidates, traces, inventory = [], [], []
    total_logs = total_bytes = 0
    for index, record in enumerate(summary['transaction_files']):
        require(record['name'] == f'transaction-{index:02}.json', 'ordered host file inventory')
        trace, trace_info, _ = read_json(args.host_dir/record['name'], 128 << 20, record['sha256'])
        require(trace_info['bytes'] == record['bytes'] and type(trace['index']) is int
                and trace['index'] == index and trace['hash'] == txs[index]['hash'], 'host transaction identity')
        require(isinstance(trace['logs'], list), 'host log array')
        logs = []
        for ordinal, row in enumerate(trace['logs']):
            require(set(row) == {'address', 'topics', 'data'} and isinstance(row['topics'], list)
                    and len(row['topics']) <= 4, 'host candidate log fields')
            logs.append(dict(index=ordinal, address=canonical_hex(row['address'], encoding, public, 20),
                topics=[canonical_hex(t, encoding, public, 32) for t in row['topics']],
                data=canonical_hex(row['data'], encoding, public)))
        output = canonical_hex(trace['output'], encoding, public)
        candidate = dict(index=index, transaction_hash=txs[index]['hash'], logs=logs, output=output)
        size = sum((len(log['data'])-2)//2 for log in logs) + (len(output)-2)//2
        total_logs += len(logs)
        total_bytes += size
        require(total_logs <= public.MAX_LOGS and total_bytes <= public.MAX_TOTAL_DATA_BYTES,
                'canonical outer public byte budget')
        candidates.append(candidate)
        traces.append(trace_info)
        inventory.append(dict(index=index, transaction_hash=txs[index]['hash'], logs=len(logs),
            output_bytes=(len(output)-2)//2, log_data_bytes=size-(len(output)-2)//2))
        del trace

    completed = {entry['transaction_index']: entry for entry in manifest['completed']}
    require(len(completed) == len(manifest['completed']) and set(range(20)) <= completed.keys(),
            'completed witnesses 0 through 19 required; no future claim invention')
    matches = []
    for index in range(20):
        entry = completed[index]
        record = entry['outputs']['message-witness.json']
        witness, witness_info, _ = read_json(Path(record['path']), 64 << 20, record['sha256'])
        require(witness_info['bytes'] == record['bytes'], 'witness byte count')
        claim = witness['claim']
        require(entry['transaction_hash'] == txs[index]['hash'], 'retained transaction identity')
        row = compare_claim(candidates[index], claim, encoding, public)
        # Some retained producers export only the full typed witness. Its
        # hash-pinned claim is the requested comparison input; no extra export
        # file, report flag or independently supplied replacement is required.
        canonical_claim = json.dumps(claim, sort_keys=True, separators=(',', ':')).encode()
        row.update(message_witness=witness_info,
                   witness_claim_canonical_json_sha256=hashlib.sha256(canonical_claim).hexdigest())
        matches.append(row)
        del witness

    candidate_info = dump(out/'byte-preimages.json', dict(schema_version=1, transactions=candidates))
    match_info = dump(out/'claim-hash-matches.json', dict(scope='Byte/hash matches only, not proof verification',
        checked_transaction_indices=list(range(20)), unchecked_transaction_indices=list(range(20, 30)),
        matches=matches, proof_verification_performed=False, full_block_acceptance=False))
    result = dict(schema_version=1, scope='Candidate host log/output bytes only; no status/gas/receipt/delta authority',
        historical_fork='Shanghai', block=18884864, source_commit=args.source_commit, source_files=sources,
        bundle=bundle_info, host_summary=summary_info, host_traces=traces,
        wg_manifest_snapshot=manifest_info, wg_status_at_snapshot=manifest['status'],
        wg_completed_indices_at_snapshot=sorted(completed), wg_input_identity_metadata_only=wg_inputs,
        output=candidate_info, claim_hash_matches=match_info, transactions=inventory,
        total_log_preimages=total_logs, total_data_bytes=total_bytes,
        checked_claim_indices=list(range(20)), remaining_claim_indices=list(range(20, 30)),
        proof_verification_performed=False, accounting_or_receipt_validation_performed=False,
        full_block_acceptance=False, no_native_or_evm_execution=True,
        remaining_obligations=['Compare all candidate bytes with the exact claims after final proof verification',
            'Canonical receipt/bloom/cumulative gas, forward fees/MPT, signatures/native recovery, withdrawals/header/fork checks'])
    manifest_output = dump(out/'manifest.json', result)
    print(json.dumps(dict(candidate=candidate_info, manifest=manifest_output,
        logs=total_logs, data_bytes=total_bytes, matched_claims=len(matches)), sort_keys=True))


if __name__ == '__main__':
    main()
