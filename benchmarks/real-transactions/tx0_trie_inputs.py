#!/usr/bin/env python3
"""Extract pinned tx0 candidate P0/Q0 trie inputs, without executing the EVM.

This checks root reconstruction and strict MPT lookups, not execution validity.
Addresses, slots, content hashes and byte preimages are data: no circuit owner,
epoch, clock, code handle, private endpoint or root authority is assigned.
P0 balances are not the current balances after generated message transfers.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import subprocess

from audit_block_input import (BUNDLE_SHA256, EMPTY_CODE_HASH, EMPTY_TRIE_ROOT,
    NodeDatabase, compact_path, decode_rlp, nibbles, require)
from derive_message_boundaries import (account_at, add_delta, adjust_accounts,
    canonical_address, intrinsic_gas, limbs, proof_nodes, public_claims)
from eth_encoding import hex_bytes, keccak, number, rlp, signed_envelope
from reconstruct_state_root import UpdatableTrie, apply_account_changes

PINNED = {
    'bundle': BUNDLE_SHA256,
    'facts': 'ce5aa71682aa29c1e5ab4f8499bb4175d7d60d9c46c288f7d76122db950df407',
    'phases': '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d',
    'delta': 'cb8952e745e81abade3f613b8c864a91d3d3f11a509644931d1f35fd77d3de9d',
    'resources': 'b4a341df3a5621eaa54aeb575955f0d99e5ff59ad19601e62c626cd077e246c8',
    'trace': '798e2f59f704d97289d2599e1a44f728c64d40d66bcdbdc6e338dfea163c3fdb',
}
TX_HASH = '0xad29c34823f2520465bb1e02280da53eb97d860aa101d741ff3ef29f7bcb1023'
MASK160 = 2**160 - 1


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def encoded(value):
    return '0x' + value.hex()


def uint256(value):
    value = number(value)
    require(0 <= value < 2**256, 'uint256 observation out of range')
    return value


def slot_key(value):
    return encoded(uint256(value).to_bytes(32, 'big'))


def operand_address(value):
    return encoded((uint256(value) & MASK160).to_bytes(20, 'big'))


def collect_observations(transaction, block, trace, resources, delta):
    """Select actual root/context/operand/delta addresses, never all 113 facts."""
    reasons = defaultdict(Counter)
    frames = defaultdict(set)
    slots = defaultdict(list)

    def address(value, reason, frame=None):
        result = canonical_address(value)
        reasons[result][reason] += 1
        if frame is not None:
            frames[result].add(frame)
        return result

    address(transaction['from'], 'root_sender')
    address(transaction['to'], 'root_target')
    address(block['miner'], 'beneficiary')
    for owner in delta['accounts']:
        address(owner, 'committed_transaction_delta')

    steps = trace['trace']['steps']
    require(len(steps) == trace['trace']['steps_total'], 'full trace truncated')
    require(all(step['sequence'] == index for index, step in enumerate(steps)), 'noncontiguous full trace sequence')
    by_sequence = {step['sequence']: step for step in steps}
    resource_steps = {}
    for record in resources['records']:
        if record['event'] == 'resource_step':
            key = record['key']
            sequence = key['sequence']
            require(sequence in by_sequence and sequence not in resource_steps, 'missing/duplicate observed step')
            step = by_sequence[sequence]
            require(all(key[name] == step[name] for name in ('host_frame_id', 'pc', 'opcode')),
                    'resource observation/full-step identity mismatch')
            resource_steps[sequence] = record
            for item in record['accounts']:
                address(item['address'], 'observed_account_operand', key['host_frame_id'])
        elif record['event'] == 'call_start':
            for field in ('caller', 'storage_address', 'code_address'):
                address(record[field], 'observed_call_' + field, record['host_frame_id'])

    account_operands = {0x31: (0, 1), 0x3b: (0, 1), 0x3c: (0, 4), 0x3f: (0, 1),
        0xf1: (1, 7), 0xf2: (1, 7), 0xf4: (1, 6), 0xfa: (1, 6), 0xff: (0, 1)}
    storage_attempts_without_access = []
    for step in steps:
        frame, sequence = step['host_frame_id'], step['sequence']
        for field in ('caller', 'storage_address', 'code_address'):
            address(step[field], 'step_' + field, frame)
        opcode = number(step['opcode'])
        stack = step['top17_stack']
        if opcode in account_operands:
            at, arity = account_operands[opcode]
            require(step['stack_height'] >= arity and len(stack) > at,
                    'account operand underflow needs an explicit failed-op domain')
            address(operand_address(stack[at]), 'opcode_operand_' + step['opcode'], frame)
        if opcode not in (0x54, 0x55):
            continue
        require(stack and sequence in resource_steps, 'storage opcode lacks stack/resource observation')
        record = resource_steps[sequence]
        storage = record['storage']
        require(record['operand_error'] is None and storage is not None, 'storage operand observation missing')
        owner, key = canonical_address(storage['address']), slot_key(storage['key'])
        require(owner == canonical_address(step['storage_address']) and key == slot_key(stack[0]),
                'storage context/operand mismatch')
        require(isinstance(storage['access_observed'], bool), 'storage access-observed flag')
        if not storage['access_observed']:
            storage_attempts_without_access.append(dict(sequence=sequence, host_frame_id=frame,
                opcode=step['opcode'], address=owner, key=key))
            continue
        address(owner, 'observed_storage_access', frame)
        slots[(owner, key)].append(dict(sequence=sequence, host_frame_id=frame, opcode=step['opcode'],
            before=storage['before'], after=storage['after'], new_operand=storage['new_operand']))
    for step in trace['trace']['calls']:
        if step['event'] in ('call', 'create'):
            for field in ('caller', 'storage_address', 'code_address'):
                address(step[field], 'full_call_' + field, step['host_frame_id'])
    return reasons, frames, slots, storage_attempts_without_access


def canonical_account(database, root, address):
    try:
        account = account_at(database, root, address)
        value = database.lookup(root, keccak(hex_bytes(address, 20)))
    except ValueError as error:
        raise ValueError(f'account lookup {encoded(root)} / {address}: {error}') from error
    storage_root = account['storage_root'] if account['exists'] else EMPTY_TRIE_ROOT
    require(account['exists'] == (value is not None), 'account existence/leaf mismatch')
    return dict(exists=account['exists'], nonce=hex(account['nonce']), balance=hex(account['balance']),
        storage_root=encoded(storage_root), code_hash=encoded(account['code_hash']),
        value_rlp=None if value is None else encoded(value),
        limb_views=dict(nonce=account['nonce'], balance=limbs(account['balance']),
            storage_root=limbs(storage_root), code_hash=limbs(account['code_hash'])))


def storage_at(database, root, key):
    try:
        value = database.lookup(root, keccak(hex_bytes(key, 32)))
    except ValueError as error:
        raise ValueError(f'storage lookup {encoded(root)} / {key}: {error}') from error
    if value is None:
        return dict(value='0x0', value_limbs=[0] * 4, value_rlp=None,
            membership='authenticated_empty_trie' if root == EMPTY_TRIE_ROOT else 'authenticated_nonmembership')
    decoded = decode_rlp(value)
    require(isinstance(decoded, bytes), 'storage value must be an RLP byte string')
    integer = int.from_bytes(decoded, 'big')
    require(0 < integer < 2**256 and value == rlp(integer), 'noncanonical/nonpositive stored integer')
    return dict(value=hex(integer), value_limbs=limbs(integer), value_rlp=encoded(value), membership='member')


def storage_path_nodes(updater, root, key):
    """Same strict node resolver as account proof_nodes, with a 32-byte slot key."""
    reference, path = root, nibbles(keccak(hex_bytes(key, 32)))
    result = {}
    for _ in range(130):
        node = updater.resolve(reference)
        if node is None:
            return result
        raw = rlp(node)
        result[keccak(raw)] = raw
        if len(node) == 17:
            if not path:
                return result
            reference, path = node[path[0]], path[1:]
        else:
            leaf, suffix = compact_path(node[0])
            if path[:len(suffix)] != suffix or leaf:
                return result
            path, reference = path[len(suffix):], node[1]
    raise ValueError('storage proof path did not terminate')


def merge_path(union, nodes):
    for key, raw in nodes.items():
        require(key not in union or union[key] == raw, 'content digest/preimage conflict')
        union[key] = raw
    return [encoded(key) for key in nodes]


def reconstruct(bundle, facts, phases, delta, trace, resources, database, updater):
    transaction = bundle['transactions'][0]['original_transaction']
    phase = phases['transactions'][0]
    block = bundle['block']
    require(transaction['hash'] == TX_HASH and phase['index'] == 0 and phase['transaction_hash'] == TX_HASH,
            'wrong transaction/phase')
    require(encoded(keccak(signed_envelope(transaction))) == TX_HASH, 'signed transaction hash')
    require(trace['index'] == delta['transaction_index'] == resources['transaction_index'] == 0 and
            trace['hash'] == delta['transaction_hash'] == resources['transaction_hash'] == TX_HASH,
            'trace/delta/resource transaction identity')
    require(all(item['bundle_sha256'] == BUNDLE_SHA256 for item in (facts, phases, delta, resources)), 'bundle binding')
    require(resources['complete'] is True and resources['error'] is None and
            all(resources[key] == 0 for key in ('pending_calls', 'pending_resumes', 'pending_steps')),
            'resource sidecar incomplete')
    require(facts['account_storage_proofs_verified'] is True and facts['bytecode_hashes_verified'] is True,
            'wrong pinned audit result')
    sender = canonical_address(transaction['from'])
    require(sender == canonical_address(trace['recovered_sender']), 'pinned recovered sender mismatch')
    initial = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    require(initial == hex_bytes(facts['parent_state_root'], 32) and
            facts['target_state_root'] == block['stateRoot'] and phases['parent_root'] == encoded(initial),
            'parent/target root context')
    gas, nonce, value = map(number, (transaction['gas'], transaction['nonce'], transaction['value']))
    kind, base = number(transaction['type']), number(block['baseFeePerGas'])
    maximum = number(transaction['maxFeePerGas'] if kind == 2 else transaction['gasPrice'])
    priority = number(transaction['maxPriorityFeePerGas']) if kind == 2 else maximum - base
    require(kind in (0, 1, 2) and 0 <= priority <= maximum and maximum >= base, 'fee-cap profile')
    price = base + min(priority, maximum - base)
    intrinsic = intrinsic_gas(transaction)
    require(price == number(transaction['gasPrice']) and intrinsic <= gas < 2**32 and nonce < 2**64 - 1,
            'price/gas/nonce profile')
    sender_before = account_at(database, initial, sender)
    require(sender_before['exists'] and sender_before['nonce'] == nonce and sender_before['code_hash'] == EMPTY_CODE_HASH,
            'sender state admission mismatch')
    require(gas * maximum + value < 2**256 and sender_before['balance'] >= gas * maximum + value,
            'maximum-cap affordability')
    start = [v for v in trace['trace']['calls'] if v['event'] == 'call' and v['parent_host_frame_id'] is None]
    end = [v for v in trace['trace']['calls'] if v['event'] == 'call_end' and v['host_frame_id'] == 0]
    observed_end = [v for v in resources['records'] if v['event'] == 'call_end' and v['host_frame_id'] == 0]
    require(len(start) == len(end) == len(observed_end) == 1 and start[0]['gas_limit'] == gas - intrinsic,
            'root message gas boundary')
    unused = 0 if trace['halt'] else end[0]['gas_remaining']
    refund = observed_end[0]['refund_counter_before_cap'] if trace['success'] else 0
    require(observed_end[0]['gas_out'] == unused and 0 <= refund < 2**63 and 0 <= unused <= gas - intrinsic,
            'root callback gas/refund mismatch')
    gross = gas - unused
    capped = min(refund, gross // 5)
    charged = gross - capped
    require((charged, capped, gross) == (trace['charged_gas'], trace['refund_gas'], trace['gross_gas_before_refund']),
            'EIP-3529 charged-gas mismatch')
    prepared, preparation = adjust_accounts(database, updater, initial, {sender: -gas * price}, {sender: 1})
    settled, _ = apply_account_changes(database, updater, initial, delta['accounts'])
    fees = {}
    add_delta(fees, sender, (unused + capped) * price)
    add_delta(fees, canonical_address(block['miner']), charged * (price - base))
    message, _ = adjust_accounts(database, updater, settled, {owner: -amount for owner, amount in fees.items()})
    settled_again, settlement = adjust_accounts(database, updater, message, fees)
    require(settled_again == settled, 'reverse-fee roundtrip failed')
    actual_roots = dict(S0=encoded(initial), P0=encoded(prepared), Q0=encoded(message), S1=encoded(settled))
    require(actual_roots == dict(S0=phase['before_root'], P0=phase['prepared_root'],
        Q0=phase['message_root'], S1=phase['settled_root']), 'accepted phase-0 root mismatch')
    require(preparation == phase['preparation_changes'] and settlement == phase['settlement_changes'],
            'accepted preparation/settlement change mismatch')
    require(all(phase[key] == actual for key, actual in [('intrinsic_gas', intrinsic), ('effective_gas_price', price),
        ('raw_refund', refund), ('capped_refund', capped), ('unused_gas', unused), ('charged_gas', charged)]),
        'accepted phase-0 arithmetic mismatch')
    require(public_claims(trace, unused, refund) == phase['candidate_message']['expected'], 'accepted public outcome mismatch')
    require(limbs(prepared) == phase['candidate_message']['old_root'] and
            limbs(message) == phase['candidate_message']['new_root'], 'candidate message root limbs')
    return transaction, phase, actual_roots, preparation, settlement


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in PINNED:
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    inputs, provenance = {}, {}
    for name, expected in PINNED.items():
        path = getattr(args, name)
        raw = path.read_bytes()
        require(digest(raw) == expected, 'pinned ' + name + ' hash mismatch')
        inputs[name] = json.loads(raw)
        provenance[name] = dict(path=str(path.resolve()), sha256=expected, bytes=len(raw))
    bundle, facts, phases, delta, resources, trace = (inputs[name] for name in
        ('bundle', 'facts', 'phases', 'delta', 'resources', 'trace'))
    project = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    require(not output.exists() and output != project and project not in output.parents, 'fresh external output required')
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(item['proof'] for item in proof['storageProof'])
    database = NodeDatabase(groups)
    updater = UpdatableTrie(database)
    transaction, phase, roots, preparation, settlement = reconstruct(
        bundle, facts, phases, delta, trace, resources, database, updater)
    reasons, frames, observations, skipped = collect_observations(transaction, bundle['block'], trace, resources, delta)
    union, accounts, slots, codes = {}, {}, {}, {}
    code_sources = {encoded(hex_bytes(key, 32)): hex_bytes(value) for key, value in bundle['code_by_keccak256'].items()}
    s0, p0, q0 = (hex_bytes(roots[key], 32) for key in ('S0', 'P0', 'Q0'))
    for address in sorted(reasons):
        before, after = canonical_account(database, p0, address), canonical_account(database, q0, address)
        before['proof_path'] = merge_path(union, proof_nodes(database, updater, p0, address))
        after['proof_path'] = merge_path(union, proof_nodes(database, updater, q0, address))
        if address in facts['accounts']:
            parent = canonical_account(database, s0, address)
            fact = facts['accounts'][address]
            require(all(parent[key] == fact[key] for key in ('exists', 'nonce', 'balance', 'storage_root', 'code_hash')),
                    'authenticated parent fact mismatch ' + address)
        accounts[address] = dict(address_limbs=limbs(hex_bytes(address, 20), 3), before=before, after=after,
            selection_reasons=dict(sorted(reasons[address].items())), observed_host_frames=sorted(frames[address]))
        for state in (before, after):
            code_hash = state['code_hash']
            if hex_bytes(code_hash, 32) == EMPTY_CODE_HASH:
                continue
            require(code_hash in code_sources, 'missing actual nonempty code image ' + code_hash)
            code = code_sources[code_hash]
            require(code and encoded(keccak(code)) == code_hash, 'nonempty code hash mismatch ' + address)
            if code_hash not in codes:
                codes[code_hash] = dict(bytes=encoded(code), length=len(code), addresses=[])
            if address not in codes[code_hash]['addresses']:
                codes[code_hash]['addresses'].append(address)
    for (address, key), records in sorted(observations.items()):
        account = accounts[address]
        parent = canonical_account(database, s0, address)
        require(parent['storage_root'] == account['before']['storage_root'], 'prepayment changed storage root')
        original = storage_at(database, hex_bytes(parent['storage_root'], 32), key)
        current = storage_at(database, hex_bytes(account['before']['storage_root'], 32), key)
        final = storage_at(database, hex_bytes(account['after']['storage_root'], 32), key)
        require(original['value'] == current['value'], 'prepayment changed storage')
        current['proof_path'] = merge_path(union, storage_path_nodes(updater, hex_bytes(account['before']['storage_root'], 32), key))
        final['proof_path'] = merge_path(union, storage_path_nodes(updater, hex_bytes(account['after']['storage_root'], 32), key))
        for index, record in enumerate(records):
            for side in ('before', 'after'):
                snapshot = record[side]
                if snapshot.get('cached'):
                    require(uint256(snapshot['original']) == number(original['value']), 'observed original storage mismatch')
            if index == 0 and record['before'].get('cached'):
                require(uint256(record['before']['current']) == number(current['value']), 'first observed current storage mismatch')
        slots.setdefault(address, {})[key] = dict(key_limbs=limbs(hex_bytes(key, 32)),
            original_value=original['value'], original_value_limbs=original['value_limbs'],
            initial_current=current, final_current=final, observations=records)
    source_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, text=True).strip()
    helper_names = ('audit_block_input.py', 'eth_encoding.py', 'derive_message_boundaries.py',
        'reconstruct_state_root.py', 'reconstruct_prefix_roots.py', 'tx0_trie_inputs.py')
    result = dict(schema_version=1, transaction_index=0, transaction_hash=TX_HASH, fork='Shanghai',
        bundle_sha256=BUNDLE_SHA256, source_commit=source_commit, roots=roots,
        root_derivation=dict(preparation_changes=preparation, settlement_changes=settlement),
        candidate_message=phase['candidate_message'], accounts=accounts, storage=slots,
        nodes={encoded(key): dict(rlp=encoded(raw), bytes=len(raw)) for key, raw in sorted(union.items())},
        codes=codes, storage_attempts_without_observed_access=skipped, provenance=provenance,
        helper_sha256={name: digest(Path(__file__).with_name(name).read_bytes()) for name in helper_names},
        scope='Candidate witness input data; no accepted private endpoints, circuit handles or standalone proof authority',
        limitations=['No EVM re-execution or execution proof is performed',
            'P0 balances are not current KV balances after message value transfers',
            'Host observations select data and cross-check values but do not authorize resource histories',
            'Inline trie nodes are included by content digest; these are not invented hashed-child references',
            'Circuit owners, epochs, code handles, clocks and complete resource/IOP closure remain coordinator obligations'])
    output.mkdir(parents=True)
    data = (json.dumps(result, sort_keys=True, separators=(',', ':')) + '\n').encode()
    (output / 'tx0-trie-inputs.json').write_bytes(data)
    manifest = dict(schema_version=1, source_commit=source_commit, roots=roots, inputs=provenance,
        output_sha256=digest(data), output_bytes=len(data), accounts=len(accounts),
        storage_slots=sum(len(items) for items in slots.values()), observed_storage_accesses=sum(map(len, observations.values())),
        nonempty_code_images=len(codes), path_preimages=len(union), newly_encoded_hashed_nodes=updater.new_nodes,
        no_evm_reexecution=True, no_standalone_proof_authority=True)
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(manifest))


if __name__ == '__main__':
    main()
