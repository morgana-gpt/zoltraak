#!/usr/bin/env python3
"""Pin one real block's data identity; no execution or block-validity decision.

The target is operator-reviewed data, not proof-supplied policy. No target,
fork, transaction count, state, run ID or owner has a default. Header hashing,
envelope decoding/recovery, trie authentication and source/fork compatibility
remain mandatory separate checks. This module does not enable a new fork.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re


MAX_TARGET_BYTES = 1 << 20
MAX_BUNDLE_BYTES = 1 << 30
TARGET_FIELDS = frozenset(('schema_version', 'chain_id', 'block_number',
    'block_hash', 'parent_hash', 'transaction_count', 'fork_label',
    'reference', 'bundle_sha256'))


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def quantity(value, bits, label):
    if type(value) is int:
        number = value
    else:
        require(isinstance(value, str) and re.fullmatch(r'0x(?:0|[1-9a-f][0-9a-f]*)', value),
            f'{label}: canonical integer quantity required')
        number = int(value, 16)
    require(0 <= number < 1 << bits, f'{label}: integer width')
    return number


def digest_text(value, prefix, label):
    require(isinstance(value, str) and re.fullmatch(prefix + r'[0-9a-f]{64}', value),
        f'{label}: exact lowercase digest required')
    return value


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, f'duplicate JSON object key: {key}')
        out[key] = value
    return out


def read_pinned_json(path, expected_sha256, maximum):
    expected_sha256 = digest_text(expected_sha256, '', 'input SHA256')
    path = Path(path).resolve()
    require(path.is_file() and path.stat().st_size <= maximum, 'input file/byte bound')
    with path.open('rb') as stream:
        raw = stream.read(maximum + 1)
    require(len(raw) <= maximum and hashlib.sha256(raw).hexdigest() == expected_sha256,
        'input bytes differ from reviewed SHA256')
    value = json.loads(raw, object_pairs_hook=unique_object)
    require(isinstance(value, dict), 'input must be a JSON object')
    return value, dict(path=str(path), sha256=expected_sha256, bytes=len(raw))


def checked_target(target):
    require(isinstance(target, dict) and set(target) == TARGET_FIELDS
        and type(target['schema_version']) is int and target['schema_version'] == 1,
        'exact target identity schema1 required')
    for name, bits in (('chain_id', 64), ('block_number', 64), ('transaction_count', 32)):
        require(type(target[name]) is int, f'{name}: target integer required')
        quantity(target[name], bits, name)
    require(target['block_number'] > 0, 'this parent-linked input domain excludes genesis')
    for name in ('block_hash', 'parent_hash'):
        digest_text(target[name], '0x', name)
    digest_text(target['bundle_sha256'], '', 'bundle SHA256')
    for name in ('fork_label', 'reference'):
        require(isinstance(target[name], str) and 0 < len(target[name]) <= 4096,
            f'explicit {name} required')
    return target


def from_bundle(bundle, target):
    """Inspect the existing extracted-bundle shape, without trusting its state.

    The caller must first pin the complete bundle bytes to target.bundle_sha256.
    Every original transaction and raw envelope is required, in order. This is
    an inventory equality check, not Keccak/RLP/signature or trie verification.
    fork_label is only the reviewed target's declaration; no compatibility is
    inferred from it. No RCS admission/run/allocator objects are constructed.
    """
    target = checked_target(target)
    block, parent = bundle['block'], bundle['parent_header']
    require(isinstance(block, dict) and isinstance(parent, dict), 'block/parent objects required')
    require(quantity(bundle['chain_id'], 64, 'bundle chain') == target['chain_id']
        and quantity(block['number'], 64, 'block number') == target['block_number']
        and quantity(parent['number'], 64, 'parent number') + 1 == target['block_number'],
        'target chain/height mismatch')
    require(block['hash'] == target['block_hash']
        and block['parentHash'] == parent['hash'] == target['parent_hash'], 'target/parent hash labels mismatch')
    body, entries = block['transactions'], bundle['transactions']
    require(isinstance(body, list) and isinstance(entries, list)
        and len(body) == len(entries) == target['transaction_count'], 'complete ordered body required')
    transactions, seen = [], set()
    for index, entry in enumerate(entries):
        require(isinstance(entry, dict) and type(entry['index']) is int and entry['index'] == index,
            'transaction inventory index gap')
        tx, envelope = entry['original_transaction'], entry['signed_envelope']
        require(isinstance(tx, dict) and isinstance(envelope, dict) and tx == body[index],
            'full original transaction differs from block body')
        tx_hash = digest_text(tx['hash'], '0x', 'transaction hash')
        require(tx_hash not in seen and envelope['transaction_hash'] == tx_hash,
            'duplicate or inconsistent transaction hash label')
        seen.add(tx_hash)
        require(tx['blockHash'] == target['block_hash']
            and quantity(tx['blockNumber'], 64, 'transaction block') == target['block_number']
            and quantity(tx['transactionIndex'], 32, 'transaction index') == index,
            'transaction block/index labels mismatch')
        encoded = envelope['raw_signed_transaction']
        require(isinstance(encoded, str) and re.fullmatch(r'0x(?:[0-9a-f]{2})+', encoded),
            'complete nonempty raw signed envelope required')
        raw = bytes.fromhex(encoded[2:])
        transactions.append(dict(index=index, transaction_hash=tx_hash,
            envelope_sha256=hashlib.sha256(raw).hexdigest(), envelope_bytes=len(raw)))
    inventory = json.dumps(transactions, sort_keys=True, separators=(',', ':')).encode()
    return dict(schema_version=1, scope=__doc__, target=dict(target),
        transactions=transactions, ordered_inventory_sha256=hashlib.sha256(inventory).hexdigest(),
        block_fields_present=sorted(block), header_hash_verified=False,
        envelope_hashes_or_signatures_verified=False, state_authenticated=False,
        execution_or_fork_compatibility_checked=False, run_namespace_assigned=False,
        owner_or_clock_assigned=False, full_block_accepted=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target', type=Path, required=True)
    parser.add_argument('--target-sha256', required=True)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    target, target_pin = read_pinned_json(args.target, args.target_sha256, MAX_TARGET_BYTES)
    checked_target(target)
    bundle, bundle_pin = read_pinned_json(args.bundle, target['bundle_sha256'], MAX_BUNDLE_BYTES)
    result = from_bundle(bundle, target)
    result.update(target_input=target_pin, bundle_input=bundle_pin,
        identity_module_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
    output = args.output.resolve()
    project = Path(__file__).resolve().parents[2]
    require(not output.exists() and output != project and project not in output.parents,
        'fresh external data output required')
    with output.open('x', encoding='utf-8') as stream:
        json.dump(result, stream, sort_keys=True, indent=2)
        stream.write('\n')
    print(json.dumps(dict(output=str(output), transactions=len(result['transactions']),
        ordered_inventory_sha256=result['ordered_inventory_sha256'], full_block_accepted=False)))


if __name__ == '__main__':
    main()
