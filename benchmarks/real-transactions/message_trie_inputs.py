#!/usr/bin/env python3
"""Extract indexed pinned message P_i/Q_i inputs with strict settled-prefix replay.

No EVM execution, witness generation, owner assignment or proof is performed.
The checked legacy tx0 extractor is unchanged; its strict pure MPT/data helpers
are reused here. Prefix deltas are reference execution data, not circuit proof.
"""
import argparse
import json
from pathlib import Path
import subprocess

from tx0_trie_inputs import (PINNED, digest, encoded, canonical_account,
    collect_observations, storage_at, storage_path_nodes, merge_path, uint256)
from audit_block_input import BUNDLE_SHA256, EMPTY_CODE_HASH, NodeDatabase, decode_rlp, require
from derive_message_boundaries import (account_at, add_delta, adjust_accounts,
    admission_for, canonical_address, intrinsic_gas, limbs, proof_nodes, public_claims)
from eth_encoding import hex_bytes, keccak, number, rlp, signed_envelope
from reconstruct_state_root import UpdatableTrie, apply_account_changes

PINS_SHA256 = '295d4fd0caf67ac0645daae27304a51330edc9b69ebf415a4b7e7f843ab6b3bc'


def load(path, expected, provenance, label):
    raw = path.read_bytes()
    require(digest(raw) == expected, label + ' hash mismatch')
    provenance[label] = dict(path=str(path.resolve()), sha256=expected, bytes=len(raw))
    return json.loads(raw)


def prefix_root(bundle, phases, directory, index, database, updater, provenance):
    current = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    checks = []
    require(index == 0 or directory is not None, 'prior deltas directory is required for index > 0')
    for prior in range(index):
        entry, phase, pin = (bundle['transactions'][prior], phases['transactions'][prior], phases['inputs'][prior])
        path = directory / f'state-delta-{prior:02}.json'
        delta = load(path, pin['delta_sha256'], provenance, f'prefix_delta_{prior:02}')
        require(pin['index'] == phase['index'] == entry['index'] == delta['transaction_index'] == prior
            and delta['schema_version'] == 1 and delta['bundle_sha256'] == BUNDLE_SHA256
            and delta['transaction_hash'] == phase['transaction_hash'] == entry['original_transaction']['hash'],
            'prefix delta/phase/body identity mismatch')
        require(encoded(current) == phase['before_root'], 'prior phase before-root discontinuity')
        current, _ = apply_account_changes(database, updater, current, delta['accounts'])
        require(encoded(current) == phase['settled_root'], 'prior delta does not reproduce settled phase root')
        checks.append(dict(transaction_index=prior, before_root=phase['before_root'],
            settled_root=encoded(current), delta_sha256=pin['delta_sha256']))
    require(encoded(current) == phases['transactions'][index]['before_root'],
        'selected transaction does not start at the fully checked settled prefix')
    return current, checks


def export_generated_nodes(union, database, initial_keys):
    """Retain canonical hashed siblings created by existing sparse updates.

    A leaf split can create a relocated sibling outside every observed lookup
    path. Paired P/Q traversal still needs its bytes to close that frontier.
    No new value is derived here: export only the updater's retained node pool.
    """
    selected = len(union)
    generated = {}
    for key in sorted(database.nodes.keys() - initial_keys):
        raw, node = database.nodes[key]
        require(raw and len(node) in (2, 17) and decode_rlp(raw) == node
            and rlp(node) == raw and keccak(raw) == key, 'generated canonical node/hash mismatch')
        generated[key] = raw
    merge_path(union, generated)
    require(len(union) <= 100000, 'exported node budget')
    return dict(policy='selected_paths_plus_updater_generated_hashes_v1',
        selected_path_preimages=selected, initial_known_hashes=len(initial_keys),
        generated_hashed_preimages=len(generated), additional_preimages=len(union)-selected,
        generated_digest_list_sha256=digest(b''.join(key.hex().encode()+b'\n' for key in generated)))


def preserve_augmentation_base(result, path, expected):
    raw = path.read_bytes()
    require(digest(raw) == expected, 'augmentation base hash mismatch')
    previous = json.loads(raw)
    require(set(previous) == set(result)-{'node_export'}, 'augmentation base schema')
    for key in previous.keys()-{'nodes', 'source_commit', 'helper_sha256', 'provenance'}:
        require(previous[key] == result[key], 'augmentation changed semantic field ' + key)
    require(set(previous['provenance']) == set(result['provenance']), 'augmentation provenance labels')
    for label, before in previous['provenance'].items():
        after = result['provenance'][label]
        require((before['sha256'], before['bytes']) == (after['sha256'], after['bytes']),
            'augmentation changed input bytes ' + label)
    for key, node in previous['nodes'].items():
        require(result['nodes'].get(key) == node, 'augmentation removed/changed old node')
    result['node_export'].update(augmentation_base=dict(path=str(path.resolve()),
        sha256=expected, bytes=len(raw)), reconstruction_provenance=result['provenance'])
    # Preserve every original provenance value/path; new reconstruction source
    # paths are explicit in node_export, not incidental semantic exceptions.
    result['provenance'] = previous['provenance']


def reconstruct(bundle, facts, phases, delta, trace, resources, index, initial, database, updater):
    entry, phase = bundle['transactions'][index], phases['transactions'][index]
    transaction, block = entry['original_transaction'], bundle['block']
    tx_hash = encoded(keccak(signed_envelope(transaction)))
    require(entry['index'] == phase['index'] == index
        and transaction['hash'] == phase['transaction_hash'] == tx_hash, 'selected signed transaction/phase identity')
    require(trace['index'] == delta['transaction_index'] == resources['transaction_index'] == index
        and trace['hash'] == delta['transaction_hash'] == resources['transaction_hash'] == tx_hash,
        'selected trace/delta/resource identity')
    require(all(item['bundle_sha256'] == BUNDLE_SHA256 for item in (facts, phases, delta, resources)), 'bundle binding')
    require(delta['schema_version'] == 1 and resources['complete'] is True and resources['error'] is None
        and all(resources[key] == 0 for key in ('pending_calls', 'pending_resumes', 'pending_steps')),
        'delta schema or incomplete resource sidecar')
    require(facts['account_storage_proofs_verified'] is True and facts['bytecode_hashes_verified'] is True,
        'pinned parent audit was not complete')
    parent = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    require(parent == hex_bytes(facts['parent_state_root'], 32) and phases['parent_root'] == encoded(parent)
        and facts['target_state_root'] == block['stateRoot'], 'parent/target context mismatch')
    sender = canonical_address(transaction['from'])
    require(sender == canonical_address(trace['recovered_sender']), 'reference recovered sender differs')
    gas, nonce, value = map(number, (transaction['gas'], transaction['nonce'], transaction['value']))
    kind, base = number(transaction['type']), number(block['baseFeePerGas'])
    maximum = number(transaction['maxFeePerGas'] if kind == 2 else transaction['gasPrice'])
    priority = number(transaction['maxPriorityFeePerGas']) if kind == 2 else maximum - base
    require(kind in (0, 1, 2) and 0 <= priority <= maximum and maximum >= base, 'fee-cap profile')
    price, intrinsic = base + min(priority, maximum - base), intrinsic_gas(transaction)
    require(price == number(transaction['gasPrice']) and intrinsic <= gas < 2**32 and nonce < 2**64 - 1,
        'price/gas/nonce profile')
    sender_before = account_at(database, initial, sender)
    require(sender_before['exists'] and sender_before['nonce'] == nonce and sender_before['code_hash'] == EMPTY_CODE_HASH,
        'selected prefix sender admission mismatch')
    require(gas * maximum + value < 2**256 and sender_before['balance'] >= gas * maximum + value,
        'maximum-cap affordability')
    starts = [v for v in trace['trace']['calls'] if v['event'] == 'call' and v['parent_host_frame_id'] is None]
    ends = [v for v in trace['trace']['calls'] if v['event'] == 'call_end' and v['host_frame_id'] == 0]
    observed = [v for v in resources['records'] if v['event'] == 'call_end' and v['host_frame_id'] == 0]
    require(len(starts) == len(ends) == len(observed) == 1 and starts[0]['gas_limit'] == gas - intrinsic,
        'selected root message gas boundary')
    unused = 0 if trace['halt'] else ends[0]['gas_remaining']
    refund = observed[0]['refund_counter_before_cap'] if trace['success'] else 0
    require(observed[0]['gas_out'] == unused and 0 <= refund < 2**63 and 0 <= unused <= gas - intrinsic,
        'root callback unused gas/raw refund mismatch')
    gross = gas - unused
    capped, charged = min(refund, gross // 5), gross - min(refund, gross // 5)
    require((charged, capped, gross) == (trace['charged_gas'], trace['refund_gas'], trace['gross_gas_before_refund']),
        'EIP-3529 charged gas mismatch')
    prepared, preparation = adjust_accounts(database, updater, initial, {sender: -gas * price}, {sender: 1})
    settled, _ = apply_account_changes(database, updater, initial, delta['accounts'])
    fees = {}
    add_delta(fees, sender, (unused + capped) * price)
    add_delta(fees, canonical_address(block['miner']), charged * (price - base))
    message, _ = adjust_accounts(database, updater, settled, {owner: -amount for owner, amount in fees.items()})
    settled_again, settlement = adjust_accounts(database, updater, message, fees)
    require(settled_again == settled, 'reverse-fee roundtrip failed')
    roots = dict(before_transaction=encoded(initial), prepared_message=encoded(prepared),
        message_result=encoded(message), settled_transaction=encoded(settled))
    require(roots == dict(before_transaction=phase['before_root'], prepared_message=phase['prepared_root'],
        message_result=phase['message_root'], settled_transaction=phase['settled_root']), 'selected phase root mismatch')
    require(preparation == phase['preparation_changes'] and settlement == phase['settlement_changes'],
        'accepted preparation/settlement changes differ')
    require(all(phase[key] == actual for key, actual in [('intrinsic_gas', intrinsic), ('effective_gas_price', price),
        ('raw_refund', refund), ('capped_refund', capped), ('unused_gas', unused), ('charged_gas', charged)]),
        'accepted selected-phase arithmetic differs')
    candidate = phase['candidate_message']
    require(public_claims(trace, unused, refund) == candidate['expected'], 'independent ordered public outcome differs')
    require(admission_for(bundle, transaction, index, price, gas - intrinsic) == candidate['admission'],
        'independent selected admission differs')
    require(limbs(prepared) == candidate['old_root'] and limbs(message) == candidate['new_root'], 'candidate root limbs differ')
    return transaction, phase, roots, preparation, settlement


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--transaction-index', type=int, required=True)
    for name in ('bundle', 'facts', 'phases', 'delta', 'resources', 'trace'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--prefix-deltas-dir', type=Path)
    parser.add_argument('--augment-from', type=Path)
    parser.add_argument('--augment-from-sha256')
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    require((args.augment_from is None) == (args.augment_from_sha256 is None),
        'augmentation requires both base path and exact hash')
    index, provenance = args.transaction_index, {}
    pins_path = Path(__file__).with_name('message-input-pins.json')
    pins = load(pins_path, PINS_SHA256, provenance, 'pins')
    require(pins['schema_version'] == 1 and pins['bundle_sha256'] == BUNDLE_SHA256
        and len(pins['transactions']) == 30 and 0 <= index < 30, 'pinned block/index domain')
    pin = pins['transactions'][index]
    require(pin['transaction_index'] == index, 'pin directory index mismatch')
    bundle = load(args.bundle, PINNED['bundle'], provenance, 'bundle')
    facts = load(args.facts, PINNED['facts'], provenance, 'facts')
    phases = load(args.phases, PINNED['phases'], provenance, 'phases')
    require(len(bundle['transactions']) == len(phases['transactions']) == len(phases['inputs']) == 30
        and phases['inputs'][index]['index'] == index
        and pin['delta_sha256'] == phases['inputs'][index]['delta_sha256'], 'phase directory/pin coverage')
    delta = load(args.delta, pin['delta_sha256'], provenance, 'delta')
    resources = load(args.resources, pin['resource_sha256'], provenance, 'resources')
    trace = load(args.trace, pin['trace_sha256'], provenance, 'trace')
    require(pin['transaction_hash'] == phases['transactions'][index]['transaction_hash'], 'selected pin/hash identity')
    project, output = Path(__file__).resolve().parents[2], args.output.resolve()
    require(not output.exists() and output != project and project not in output.parents, 'fresh external output required')
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(item['proof'] for item in proof['storageProof'])
    database = NodeDatabase(groups)
    initial_node_keys = frozenset(database.nodes)
    updater = UpdatableTrie(database)
    initial, prefix_checks = prefix_root(bundle, phases, args.prefix_deltas_dir, index, database, updater, provenance)
    transaction, phase, roots, preparation, settlement = reconstruct(
        bundle, facts, phases, delta, trace, resources, index, initial, database, updater)
    reasons, frames, observations, skipped = collect_observations(transaction, bundle['block'], trace, resources, delta)
    union, accounts, slots, codes = {}, {}, {}, {}
    code_sources = {encoded(hex_bytes(key, 32)): hex_bytes(value) for key, value in bundle['code_by_keccak256'].items()}
    parent, prepared, message = (hex_bytes(value, 32) for value in
        (bundle['parent_header']['stateRoot'], roots['prepared_message'], roots['message_result']))
    for address in sorted(reasons):
        before, after = canonical_account(database, prepared, address), canonical_account(database, message, address)
        before['proof_path'] = merge_path(union, proof_nodes(database, updater, prepared, address))
        after['proof_path'] = merge_path(union, proof_nodes(database, updater, message, address))
        if address in facts['accounts']:
            authenticated_parent, fact = canonical_account(database, parent, address), facts['accounts'][address]
            require(all(authenticated_parent[key] == fact[key] for key in ('exists', 'nonce', 'balance', 'storage_root', 'code_hash')),
                'authenticated block-parent fact mismatch ' + address)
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
        transaction_start = canonical_account(database, initial, address)
        require(transaction_start['storage_root'] == account['before']['storage_root'], 'prepayment changed storage root')
        original = storage_at(database, hex_bytes(transaction_start['storage_root'], 32), key)
        current = storage_at(database, hex_bytes(account['before']['storage_root'], 32), key)
        final = storage_at(database, hex_bytes(account['after']['storage_root'], 32), key)
        require(original['value'] == current['value'], 'prepayment changed storage')
        current['proof_path'] = merge_path(union, storage_path_nodes(updater, hex_bytes(account['before']['storage_root'], 32), key))
        final['proof_path'] = merge_path(union, storage_path_nodes(updater, hex_bytes(account['after']['storage_root'], 32), key))
        for ordinal, record in enumerate(records):
            for side in ('before', 'after'):
                snapshot = record[side]
                if snapshot.get('cached'):
                    require(uint256(snapshot['original']) == number(original['value']), 'observed transaction-original storage differs')
            if ordinal == 0 and record['before'].get('cached'):
                require(uint256(record['before']['current']) == number(current['value']), 'first observed current storage differs')
        slots.setdefault(address, {})[key] = dict(key_limbs=limbs(hex_bytes(key, 32)),
            original_value=original['value'], original_value_limbs=original['value_limbs'],
            initial_current=current, final_current=final, observations=records)
    node_export = export_generated_nodes(union, database, initial_node_keys)
    source_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, text=True).strip()
    helper_names = ('audit_block_input.py', 'eth_encoding.py', 'derive_message_boundaries.py',
        'reconstruct_state_root.py', 'reconstruct_prefix_roots.py', 'tx0_trie_inputs.py',
        'message_trie_inputs.py', 'message-input-pins.json')
    result = dict(schema_version=2, transaction_index=index, transaction_hash=transaction['hash'], fork='Shanghai',
        bundle_sha256=BUNDLE_SHA256, source_commit=source_commit, roots=roots,
        root_indices=dict(before_transaction=index, settled_transaction=index + 1),
        root_derivation=dict(checked_prior_deltas=prefix_checks, preparation_changes=preparation, settlement_changes=settlement),
        candidate_message=phase['candidate_message'], accounts=accounts, storage=slots,
        nodes={encoded(key): dict(rlp=encoded(raw), bytes=len(raw)) for key, raw in sorted(union.items())},
        codes=codes, storage_attempts_without_observed_access=skipped, provenance=provenance,
        node_export=node_export,
        helper_sha256={name: digest(Path(__file__).with_name(name).read_bytes()) for name in helper_names},
        scope='Candidate witness input data; no accepted private endpoints, circuit handles or standalone proof authority',
        limitations=['No EVM re-execution or execution proof is performed',
            'Prefix roots are derived from pinned host deltas, not separately committed chain headers',
            'Prepared balances are not current KV balances after generated message transfers',
            'Host observations select/cross-check data but do not authorize resource histories',
            'Zero values require strict MPT nonmembership or authenticated empty trie',
            'Circuit owners, epochs, code handles, clocks and complete resource/IOP closure remain coordinator obligations'])
    if args.augment_from is not None:
        preserve_augmentation_base(result, args.augment_from, args.augment_from_sha256)
    output.mkdir(parents=True)
    data = (json.dumps(result, sort_keys=True, separators=(',', ':')) + '\n').encode()
    filename = f'message-trie-inputs-{index:02}.json'
    (output / filename).write_bytes(data)
    manifest = dict(schema_version=2, transaction_index=index, transaction_hash=transaction['hash'],
        source_commit=source_commit, roots=roots, inputs=result['provenance'], checked_prior_deltas=len(prefix_checks),
        output_file=filename, output_sha256=digest(data), output_bytes=len(data), accounts=len(accounts),
        storage_slots=sum(len(items) for items in slots.values()), observed_storage_accesses=sum(map(len, observations.values())),
        nonempty_code_images=len(codes), path_preimages=len(union), newly_encoded_hashed_nodes=updater.new_nodes,
        node_export=node_export, no_evm_reexecution=True, no_standalone_proof_authority=True)
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(manifest))


if __name__ == '__main__':
    main()
