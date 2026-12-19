#!/usr/bin/env python3
"""Fetch and authenticate a bounded header chain for an explicit target.

This supplies BLOCKHASH advice, not consensus authority or fork validation.
Every downloaded header must hash canonically and link back from the pinned
target parent. The original execution-witness files remain unchanged.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import resource
import urllib.request

import ethereum_header_identity as identity


MAX_RESPONSE_BYTES = 16 << 20
RPC_URL = 'https://ethereum-rpc.publicnode.com'


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def save_fresh(path, value):
    with path.open('x', encoding='utf-8') as stream:
        json.dump(value, stream, sort_keys=True, indent=2)
        stream.write('\n')


def fetch_batch(numbers):
    request_body = json.dumps([
        dict(jsonrpc='2.0', id=number, method='eth_getBlockByNumber',
             params=[hex(number), False]) for number in numbers
    ]).encode()
    request = urllib.request.Request(RPC_URL, data=request_body,
        headers={'Content-Type': 'application/json'}, method='POST')
    with urllib.request.urlopen(request, timeout=30) as response:
        identity.require(response.status == 200, 'RPC HTTP status differs')
        raw = response.read(MAX_RESPONSE_BYTES + 1)
    identity.require(len(raw) <= MAX_RESPONSE_BYTES, 'RPC response byte bound')
    document = json.loads(raw, object_pairs_hook=identity.unique_object)
    identity.require(isinstance(document, list) and len(document) == len(numbers),
        'complete RPC batch response required')
    headers = {}
    for item in document:
        identity.require(isinstance(item, dict) and item.get('jsonrpc') == '2.0'
            and 'error' not in item and type(item.get('id')) is int
            and item['id'] in numbers and item['id'] not in headers
            and isinstance(item.get('result'), dict), 'successful unique RPC header response required')
        headers[item['id']] = item['result']
    return raw, headers


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target-header', type=Path, required=True)
    parser.add_argument('--target-sha256', required=True)
    parser.add_argument('--target-hash', required=True)
    parser.add_argument('--header-member', choices=('root', 'result'), required=True)
    parser.add_argument('--header-schema', choices=tuple(identity.SCHEMAS), required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    resource.setrlimit(resource.RLIMIT_AS, (1 << 30, 1 << 30))
    target_path = args.target_header.resolve()
    identity.require(target_path.is_file() and target_path.stat().st_size <= identity.MAX_JSON_BYTES,
        'bounded target header input required')
    raw = target_path.read_bytes()
    identity.require(digest(raw) == args.target_sha256, 'target input differs from reviewed SHA256')
    document = json.loads(raw, object_pairs_hook=identity.unique_object)
    if args.header_member == 'result':
        identity.require(document.get('jsonrpc') == '2.0' and 'error' not in document,
            'successful target JSON-RPC response required')
        target = document['result']
    else:
        target = document
    target_identity = identity.header_identity(target, args.header_schema, args.target_hash)
    number = target_identity['block_number']
    identity.require(number >= 256, 'this acquisition requires a full 256-ancestor window')
    output = args.output.resolve()
    project = Path(__file__).resolve().parents[2]
    identity.require(not output.exists() and output != project and project not in output.parents,
        'fresh external output required')
    output.mkdir(parents=True)
    numbers = list(range(number - 256, number))
    batches = [numbers[start:start + 16] for start in range(0, 256, 16)]
    all_headers, inputs = {}, []
    with ThreadPoolExecutor(max_workers=4) as executor:
        for index, (response, headers) in enumerate(executor.map(fetch_batch, batches)):
            path = output / f'rpc-batch-{index:02}.json'
            with path.open('xb') as stream:
                stream.write(response)
            inputs.append(dict(path=path.name, bytes=len(response), sha256=digest(response)))
            identity.require(not all_headers.keys() & headers.keys(), 'duplicate ancestor number')
            all_headers.update(headers)
            print(json.dumps(dict(event='downloaded', batches=index + 1,
                headers=len(all_headers))), flush=True)
    identity.require(set(all_headers) == set(numbers), 'complete 256-header inventory required')
    expected_hash = target_identity['parent_hash']
    ancestors = []
    for expected_number in reversed(numbers):
        result = identity.header_identity(all_headers[expected_number],
            args.header_schema, expected_hash)
        identity.require(result['block_number'] == expected_number, 'ancestor number/link mismatch')
        ancestors.append(dict(number=expected_number, hash=result['block_hash'],
            parent_hash=result['parent_hash'], rlp=result['canonical_rlp']))
        expected_hash = result['parent_hash']
    report = dict(schema_version=1, scope=__doc__,
        target=dict(number=number, hash=target_identity['block_hash'],
            parent_hash=target_identity['parent_hash'], input_sha256=args.target_sha256),
        header_schema=args.header_schema, ancestors=ancestors,
        source_url=RPC_URL, raw_responses=inputs,
        source_sha256=digest(Path(__file__).read_bytes()),
        identity_module_sha256=digest(Path(identity.__file__).read_bytes()),
        helper_sha256=dict(identity.HELPER_SHA256),
        canonical_hashes_and_parent_links_checked=True,
        header_count=256, consensus_verified=False, fork_activation_verified=False,
        evm_execution_performed=False, full_block_accepted=False)
    save_fresh(output / 'ancestor-headers.json', report)
    print(json.dumps(dict(event='passed', headers=256,
        output=str(output / 'ancestor-headers.json'),
        sha256=digest((output / 'ancestor-headers.json').read_bytes()))), flush=True)


if __name__ == '__main__':
    main()
