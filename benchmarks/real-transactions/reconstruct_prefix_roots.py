#!/usr/bin/env python3
"""Derive host-replay transaction prefix roots and check post-withdrawal state."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_block_input import BUNDLE_SHA256, EMPTY_CODE_HASH, NodeDatabase, decode_rlp, require
from eth_encoding import hex_bytes, keccak, number
from reconstruct_state_root import UpdatableTrie, apply_account_changes


def apply_withdrawals(database, updater, initial_root, withdrawals):
    current = initial_root
    credits = {}
    for withdrawal in withdrawals:
        address = '0x' + hex_bytes(withdrawal['address'], 20).hex()
        if address not in credits:
            original = database.lookup(current, keccak(hex_bytes(address, 20)))
            account = decode_rlp(original) if original is not None else None
            require(account is None or isinstance(account, list) and len(account) == 4, 'withdrawal account leaf')
            nonce = int.from_bytes(account[0], 'big') if account else 0
            balance = int.from_bytes(account[1], 'big') if account else 0
            code_hash = account[3] if account else EMPTY_CODE_HASH
            credits[address] = dict(exists=True, nonce=hex(nonce), balance=hex(balance),
                code_hash='0x' + code_hash.hex(), storage_reset=False, storage_changes={})
        amount = number(withdrawal['amount'])
        require(0 < amount < 2**64, 'this pinned withdrawal fixture requires a positive uint64 amount')
        credits[address]['balance'] = hex(number(credits[address]['balance']) + amount * 10**9)
    current, withdrawal_counts = apply_account_changes(database, updater, current, credits)
    return current, withdrawal_counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--deltas', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    raw = args.bundle.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == BUNDLE_SHA256, 'unexpected source bundle hash')
    bundle = json.loads(raw)
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(item['proof'] for item in proof['storageProof'])
    database = NodeDatabase(groups)
    updater = UpdatableTrie(database)
    initial = current = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    target = hex_bytes(bundle['block']['stateRoot'], 32)
    files = sorted(args.deltas.glob('state-delta-*.json'))
    require(len(files) == len(bundle['transactions']) == 30, 'exact transaction delta coverage required')
    prefixes = []
    for index, (entry, path) in enumerate(zip(bundle['transactions'], files)):
        require(path.name == f'state-delta-{index:02}.json', 'delta filename/order')
        delta_raw = path.read_bytes()
        delta = json.loads(delta_raw)
        require(delta['schema_version'] == 1 and delta['bundle_sha256'] == BUNDLE_SHA256, 'delta schema/source')
        require(delta['transaction_index'] == entry['index'] == index and
                delta['transaction_hash'] == entry['original_transaction']['hash'], 'delta transaction binding')
        before = current
        current, counts = apply_account_changes(database, updater, current, delta['accounts'])
        prefixes.append(dict(index=index, transaction_hash=delta['transaction_hash'],
            before_root='0x' + before.hex(), after_root='0x' + current.hex(),
            delta_sha256=hashlib.sha256(delta_raw).hexdigest(), **counts))
    transaction_final = current
    current, withdrawal_counts = apply_withdrawals(database, updater, current, bundle['block']['withdrawals'])
    require(current == target, 'sequential deltas plus withdrawals differ from full target state root')
    project = Path(__file__).resolve().parents[2]
    report = dict(schema_version=1,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, text=True).strip(),
        bundle_sha256=BUNDLE_SHA256, parent_state_root='0x' + initial.hex(),
        after_transactions_root='0x' + transaction_final.hex(), target_state_root='0x' + current.hex(),
        transaction_prefixes=prefixes, withdrawals=len(bundle['block']['withdrawals']), withdrawal_changes=withdrawal_counts,
        scope='host-derived settled transaction prefix roots; final root checked including all unopened subtrees',
        limitations=['Intermediate roots are derived from reference-execution deltas, not independent chain commitments',
            'These are settled transaction roots, not post-prepayment message roots',
            'No RCS frames, execution proof or cryptographic native bridge is supplied by this calculation'])
    require(not args.output.exists(), 'fresh output file required')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({key: value for key, value in report.items() if key != 'transaction_prefixes'}))


if __name__ == '__main__':
    main()
