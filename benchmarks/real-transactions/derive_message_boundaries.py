#!/usr/bin/env python3
"""Derive authenticated preparation/message/fee roots from the pinned host replay.

These are candidate message statements. Execution outcomes remain reference
advice until actual component frames and their proof bind the message claim.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_block_input import (BUNDLE_SHA256, EMPTY_CODE_HASH, NodeDatabase,
    decode_rlp, require)
from eth_encoding import hex_bytes, keccak, number, rlp, signed_envelope
from reconstruct_state_root import UpdatableTrie, apply_account_changes
from reconstruct_prefix_roots import apply_withdrawals


def limbs(value, width=4):
    integer = int.from_bytes(value, 'big') if isinstance(value, bytes) else number(value)
    require(0 <= integer < 2**(64 * width), 'limb integer out of range')
    return [(integer >> (64 * index)) & (2**64 - 1) for index in range(width)]


def canonical_address(value):
    return '0x' + hex_bytes(value, 20).hex()


def account_at(database, root, address):
    encoded = database.lookup(root, keccak(hex_bytes(address, 20)))
    if encoded is None:
        return dict(exists=False, nonce=0, balance=0, storage_root=None, code_hash=EMPTY_CODE_HASH)
    fields = decode_rlp(encoded)
    require(isinstance(fields, list) and len(fields) == 4 and all(isinstance(item, bytes) for item in fields),
            'account leaf must contain four byte strings')
    nonce, balance = (int.from_bytes(item, 'big') for item in fields[:2])
    require(nonce < 2**64 and balance < 2**256 and len(fields[2]) == len(fields[3]) == 32,
            'account field widths')
    require(encoded == rlp([nonce, balance, fields[2], fields[3]]), 'noncanonical account integers')
    return dict(exists=True, nonce=nonce, balance=balance, storage_root=fields[2], code_hash=fields[3])


def adjust_accounts(database, updater, root, balance_deltas, nonce_deltas=None):
    nonce_deltas = nonce_deltas or {}
    changes = {}
    for address in sorted(set(balance_deltas) | set(nonce_deltas)):
        amount, nonce_delta = balance_deltas.get(address, 0), nonce_deltas.get(address, 0)
        if amount == nonce_delta == 0:
            continue
        account = account_at(database, root, address)
        # This pinned no-destruction block has existing nonempty fee actors.
        # Reverse settlement cannot infer whether an otherwise empty account
        # existed after execution, so fail instead of inventing that bit.
        require(account['exists'], 'accounting actor absence needs explicit post-message existence evidence')
        balance, nonce = account['balance'] + amount, account['nonce'] + nonce_delta
        require(0 <= balance < 2**256 and 0 <= nonce < 2**64, 'accounting arithmetic overflow/underflow')
        require(balance != 0 or nonce != 0 or account['code_hash'] != EMPTY_CODE_HASH,
                'ambiguous empty-account existence during reverse settlement')
        changes[address] = dict(exists=True, nonce=hex(nonce), balance=hex(balance),
            code_hash='0x' + account['code_hash'].hex(), storage_reset=False, storage_changes={})
    updated, _ = apply_account_changes(database, updater, root, changes)
    return updated, changes


def add_delta(deltas, address, amount):
    deltas[address] = deltas.get(address, 0) + amount


def intrinsic_gas(transaction):
    require(transaction.get('to') is not None, 'this pinned first block uses CALL transactions only')
    data = hex_bytes(transaction['input'])
    access = transaction.get('accessList') or []
    return 21000 + 4 * data.count(0) + 16 * (len(data) - data.count(0)) + 2400 * len(access) + 1900 * sum(len(item['storageKeys']) for item in access)


def public_claims(replay, unused_gas, raw_refund):
    output = hex_bytes(replay.get('output'))
    events = []
    for index, event in enumerate(replay['logs']):
        topics, data = event['topics'], hex_bytes(event['data'])
        require(len(topics) <= 4, 'too many EVM log topics')
        events.append(dict(index=index, address=limbs(hex_bytes(event['address'], 20), 3),
            topic_count=len(topics), topics=[limbs(hex_bytes(topic, 32)) for topic in topics] + [[0] * 4] * (4 - len(topics)),
            data_length=len(data), data_hash=limbs(keccak(data))))
    status = 0 if replay['success'] else 2 if replay['halt'] else 1
    return dict(summary=dict(status=status, unused_gas=unused_gas, refund_bits=raw_refund % 2**64,
        output_size=len(output), output_hash=limbs(keccak(output)), log_count=len(events)), events=events)


def admission_for(bundle, transaction, index, effective_price, execution_gas):
    block = bundle['block']
    sender, target, beneficiary = map(canonical_address, (transaction['from'], transaction['to'], block['miner']))
    warm_accounts = {canonical_address('0x' + value.to_bytes(20, 'big').hex()) for value in range(1, 10)}
    warm_accounts.update((sender, target, beneficiary))
    warm_slots = set()
    for entry in transaction.get('accessList') or []:
        address = canonical_address(entry['address'])
        warm_accounts.add(address)
        warm_slots.update((address, hex_bytes(slot, 32)) for slot in entry['storageKeys'])
    run = number(block['number']) * 64 + index
    return dict(run=run, generation=run, initial_clock=10, kind='call', caller=limbs(hex_bytes(sender, 20), 3),
        target=limbs(hex_bytes(target, 20), 3), value=limbs(transaction['value']), gas=execution_gas,
        input=dict(owner=2**48 + index, offset=0, bytes=list(hex_bytes(transaction['input']))),
        environment=dict(gas_price=limbs(effective_price), coinbase=limbs(hex_bytes(beneficiary, 20), 3),
            timestamp=limbs(block['timestamp']), block_number=limbs(block['number']), previous_randao=limbs(hex_bytes(block['mixHash'], 32)),
            gas_limit=limbs(block['gasLimit']), chain_id=limbs(bundle['chain_id']), base_fee=limbs(block['baseFeePerGas']),
            blob_base_fee=[0] * 4, block_hashes=[dict(number=limbs(number(block['number']) - 1),
                hash=limbs(hex_bytes(bundle['parent_header']['hash'], 32)))], blob_hashes=[]),
        warm_accounts=[limbs(hex_bytes(address, 20), 3) for address in sorted(warm_accounts)],
        warm_slots=[dict(owner=limbs(hex_bytes(address, 20), 3), slot=limbs(slot)) for address, slot in sorted(warm_slots)])


def proof_nodes(database, updater, root, address):
    from audit_block_input import compact_path, nibbles
    reference, path = root, nibbles(keccak(hex_bytes(address, 20)))
    result = {}
    for _ in range(130):
        node = updater.resolve(reference)
        if node is None:
            return result
        encoded = rlp(node)
        result[keccak(encoded)] = encoded
        if len(node) == 17:
            if not path:
                return result
            reference, path = node[path[0]], path[1:]
        else:
            leaf, suffix = compact_path(node[0])
            if path[:len(suffix)] != suffix or leaf:
                return result
            path, reference = path[len(suffix):], node[1]
    raise ValueError('account proof path did not terminate')


def encoded_account(account):
    require(account['exists'], 'tx29 adapter requires both existing accounts')
    return dict(exists=True, nonce=account['nonce'], balance=limbs(account['balance']),
        storage_root=limbs(account['storage_root']), code_hash=limbs(account['code_hash']))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--replay', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    bundle_raw = args.bundle.read_bytes()
    require(hashlib.sha256(bundle_raw).hexdigest() == BUNDLE_SHA256, 'pinned bundle hash')
    bundle = json.loads(bundle_raw)
    root_dir = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    require(not output.exists() and output != root_dir and root_dir not in output.parents, 'fresh external output required')
    output.mkdir(parents=True)
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(entry['proof'] for entry in proof['storageProof'])
    database = NodeDatabase(groups)
    updater = UpdatableTrie(database)
    current = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    block = bundle['block']
    base_fee, beneficiary = number(block['baseFeePerGas']), canonical_address(block['miner'])
    phases, inputs = [], []
    for index, entry in enumerate(bundle['transactions']):
        transaction = entry['original_transaction']
        replay_path, delta_path = (args.replay / f'{kind}-{index:02}.json' for kind in ('transaction', 'state-delta'))
        replay_raw, delta_raw = replay_path.read_bytes(), delta_path.read_bytes()
        replay, delta = json.loads(replay_raw), json.loads(delta_raw)
        transaction_hash = '0x' + keccak(signed_envelope(transaction)).hex()
        require(replay['index'] == delta['transaction_index'] == entry['index'] == index and
                replay['hash'] == delta['transaction_hash'] == transaction['hash'] == transaction_hash, 'transaction order/hash binding')
        require(delta['schema_version'] == 1 and delta['bundle_sha256'] == BUNDLE_SHA256, 'delta source/schema')
        sender = canonical_address(transaction['from'])
        require(canonical_address(replay['recovered_sender']) == sender, 'reference signer mismatch')
        gas_limit, nonce, value = map(number, (transaction['gas'], transaction['nonce'], transaction['value']))
        kind = number(transaction['type'])
        maximum_price = number(transaction['maxFeePerGas'] if kind == 2 else transaction['gasPrice'])
        priority_cap = number(transaction['maxPriorityFeePerGas']) if kind == 2 else maximum_price - base_fee
        require(kind in (0, 1, 2) and 0 <= priority_cap <= maximum_price and maximum_price >= base_fee,
                'Shanghai type/fee caps')
        effective_price = base_fee + min(priority_cap, maximum_price - base_fee)
        require(effective_price == number(transaction['gasPrice']), 'effective price differs from original body')
        intrinsic = intrinsic_gas(transaction)
        require(intrinsic <= gas_limit < 2**32 and nonce < 2**64 - 1, 'gas/nonce profile')
        sender_before = account_at(database, current, sender)
        require(sender_before['exists'] and sender_before['nonce'] == nonce and sender_before['code_hash'] == EMPTY_CODE_HASH,
                'sender nonce/existence/code admission')
        require(gas_limit * maximum_price + value < 2**256 and sender_before['balance'] >= gas_limit * maximum_price + value,
                'maximum-cap affordability')
        starts = [event for event in replay['trace']['calls'] if event['event'] in ('call', 'create') and event['parent_host_frame_id'] is None]
        ends = [event for event in replay['trace']['calls'] if event['event'] in ('call_end', 'create_end') and event['host_frame_id'] == 0]
        require(len(starts) == len(ends) == 1 and starts[0]['gas_limit'] == gas_limit - intrinsic,
                'root message execution budget')
        unused_gas = 0 if replay['halt'] else ends[0]['gas_remaining']
        raw_refund = ends[0]['refund_counter_before_cap'] if replay['success'] else 0
        require(0 <= raw_refund < 2**63 and 0 <= unused_gas <= gas_limit - intrinsic, 'message gas/refund domain')
        gross_used = gas_limit - unused_gas
        capped_refund = min(raw_refund, gross_used // 5)
        charged = gross_used - capped_refund
        require((charged, capped_refund, gross_used) == (replay['charged_gas'], replay['refund_gas'], replay['gross_gas_before_refund']),
                'EIP-3529 refund and charged gas')
        before = current
        settled, _ = apply_account_changes(database, updater, before, delta['accounts'])
        prepared, preparation = adjust_accounts(database, updater, before, {sender: -gas_limit * effective_price}, {sender: 1})
        fee_deltas = {}
        add_delta(fee_deltas, sender, (unused_gas + capped_refund) * effective_price)
        add_delta(fee_deltas, beneficiary, charged * (effective_price - base_fee))
        message_root, reverse_fees = adjust_accounts(database, updater, settled, {address: -amount for address, amount in fee_deltas.items()})
        checked_settled, settlement = adjust_accounts(database, updater, message_root, fee_deltas)
        require(checked_settled == settled, 'settlement does not reproduce full settled trie')
        candidate = dict(admission=admission_for(bundle, transaction, index, effective_price, gas_limit - intrinsic),
            old_root=limbs(prepared), new_root=limbs(message_root), expected=public_claims(replay, unused_gas, raw_refund))
        phase = dict(index=index, transaction_hash=transaction_hash,
            before_root='0x' + before.hex(), prepared_root='0x' + prepared.hex(),
            message_root='0x' + message_root.hex(), settled_root='0x' + settled.hex(),
            intrinsic_gas=intrinsic, effective_gas_price=effective_price, raw_refund=raw_refund,
            capped_refund=capped_refund, unused_gas=unused_gas, charged_gas=charged,
            preparation_changes=preparation, settlement_changes=settlement,
            candidate_message=candidate)
        phases.append(phase)
        inputs.append(dict(index=index, replay_sha256=hashlib.sha256(replay_raw).hexdigest(), delta_sha256=hashlib.sha256(delta_raw).hexdigest()))
        if index == 29:
            addresses = sorted({sender, canonical_address(transaction['to'])})
            nodes = {}
            accounts = []
            for address in addresses:
                nodes.update(proof_nodes(database, updater, prepared, address))
                nodes.update(proof_nodes(database, updater, message_root, address))
                accounts.append(dict(address=limbs(hex_bytes(address, 20), 3),
                    before=encoded_account(account_at(database, prepared, address)),
                    after=encoded_account(account_at(database, message_root, address))))
            adapter = dict(schema_version=1, bundle_sha256=BUNDLE_SHA256, transaction_hash=transaction_hash,
                **candidate, accounts=accounts, nodes=[dict(digest=limbs(digest), bytes=list(encoded)) for digest, encoded in sorted(nodes.items())],
                scope='real transaction29 message candidate conditional on the host-derived prefix and verified preparation/fees; no RCS frames yet')
            (output / 'tx29-adapter-input.json').write_text(json.dumps(adapter, indent=2) + '\n')
        current = settled
    final_root, withdrawal_changes = apply_withdrawals(database, updater, current, block['withdrawals'])
    require(final_root == hex_bytes(block['stateRoot'], 32), 'full settled block plus withdrawals differs from target header')
    source_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root_dir, text=True).strip()
    report = dict(schema_version=1, source_commit=source_commit, bundle_sha256=BUNDLE_SHA256,
        parent_root=bundle['parent_header']['stateRoot'], after_transactions_root='0x' + current.hex(),
        transactions=phases, inputs=inputs, target_root='0x' + final_root.hex(), withdrawal_changes=withdrawal_changes, raw_refund_source='root call/create callback before Revm final refund cap',
        scope='actual host-derived message candidates plus checked authenticated preparation/settlement arithmetic',
        limitations=['Execution outcomes require actual component frames/proof; this is not a block proof',
            'Reference signer recovery is checked by the separately pinned replay, not re-executed in this Python generator',
            'Fee actors must remain existing/nonempty; creation/deletion ambiguity fails closed',
            'Message allocator endpoints and component resource clocks are generated by the witness adapter'])
    (output / 'message-boundaries.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(dict(source_commit=source_commit, transactions=len(phases), after_transactions_root=report['after_transactions_root'],
        tx29_prepared_root=phases[-1]['prepared_root'], tx29_message_root=phases[-1]['message_root'],
        tx29_adapter_sha256=hashlib.sha256((output / 'tx29-adapter-input.json').read_bytes()).hexdigest())))


if __name__ == '__main__':
    main()
