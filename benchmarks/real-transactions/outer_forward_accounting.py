#!/usr/bin/env python3
"""Forward accounting of a proof-verified contiguous historical message prefix.

No host trace/delta/phase input exists. This is NOT a complete block verifier.
Both verifier policies and the crypto executables have reviewed literal pins;
there is no executable/source/key hash override supplied by a proof producer.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts').resolve()
BUNDLE_SHA = '93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad'
SOURCE_SHA = '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
VERIFIER_EXECUTABLE_SHA = '6697d6bbdc0f641728545d2c8c629bfc36e8de75b2ddcd2f67260b3bf1c6476d'
# This must be a reviewed trusted-build constant, never a CLI/evidence field.
SIGNATURE_EXECUTABLE_SHA = 'd6e3f31157e6e61ffee71bfb7d9c8aefec2c5894a93837def915fef04807e93f'
NATIVE_EXECUTABLE_SHA = 'dfa8006a3f9c49321039bd47b10b44f1deaf954a1170d449bdeaa3cf7a3a6f93'
ORIGINAL_PROGRAM_ID = 'Digest([151, 85, 170, 58, 61, 23, 63, 224, 225, 246, 112, 119, 214, 44, 111, 244, 228, 94, 137, 26, 4, 240, 78, 166, 227, 60, 180, 109, 231, 244, 152, 12])'
GUARDED_SOURCE_SHA = 'b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322'
GUARDED_WORKER_SHA = 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff'
GUARDED_PROGRAM_ID = 'Digest([177, 114, 169, 47, 4, 205, 143, 182, 68, 234, 231, 107, 82, 72, 192, 123, 186, 43, 219, 75, 99, 88, 108, 40, 206, 187, 13, 151, 27, 199, 217, 245])'
GUARDED_VERIFIER_EXECUTABLE_SHA = 'b540a0f0d6fed0c1466d3af6d19d2a3f17c151b2d142ffa2c477a50ca0daf93a'
SOURCE_PINS = {
    'benchmarks/real-transactions/audit_block_input.py': '0646d210cc9a1b217117bb4da6d3cb7972d7456168fa75ebdae8352674410ffd',
    'benchmarks/real-transactions/derive_message_boundaries.py': '6a9be244f48d446187f5df5bcd700d1a9b62eaa947e97e8d3fbb284b8ca30c47',
    'benchmarks/real-transactions/reconstruct_state_root.py': 'c67ce7455922e6b9f87d16d65a22f67eb0ba0725e93a675c01d68344d7f4f68c',
    'benchmarks/real-transactions/reconstruct_prefix_roots.py': '1bf2b8046396dfdae9264a7b43414130b317b927e400f168c6fc5c8993205f6e',
    'benchmarks/real-transactions/eth_encoding.py': '4063f0b818d6bb61ff6f491e45ddc55c5f51a9cb281d5b25e8c89196d3760166',
    'benchmarks/real-transactions/verify_message_batch_run.py': '4897ec89880f890c255b124c12b090f9ab09ecb40b96e4657ba4f5f22dee99c1',
    'benchmarks/word-chiplets/sha3-replay/make-fixtures.py': '3fa91198adf39e2711447c9638ae0e761da32b4144b5d8abbac9b32aa646e00c',
    'tools/rsp-offline-replay/Cargo.toml': 'a701169b0c830192565646c98e720f8b4fca4007a45cbe957ca5c7d5f09a0bd4',
    'tools/rsp-offline-replay/Cargo.lock': '1ae16b1e5501549a341d4e773f1ea7dcc647775d24d83a75bbf0dbf3cabd09b6',
    'tools/rsp-offline-replay/src/bin/check_block_transaction_signatures.rs': 'ea07b9ad57d728b08d482ed79c50837f2b429a5b2f3d59d5e7f5fe2e066ff436',
    'tools/rsp-offline-replay/src/bin/check_native_receipts.rs': 'd22f716ccd4fa6b620a85f97a0f4e6546de178b7a0627221eb0cbdeb0eda486c',
    'benchmarks/real-transactions/outer_public_bytes.py': 'dca5b64d7c5546f965dade4c829dabfd81cf2e3ab500ff4bdda77d595d15e6ef',
    'benchmarks/real-transactions/fixed_key_overlap_profile.py': '66716c27d0fee63abf68fe5c728b1c5fd06c028695bba7bca4a406dfc68e6d15',
    'benchmarks/real-transactions/fixed-key-overlap-profile.json': 'bb4d3f0252117e4ef3cbfd7a85f49749139388c323f26658e850042f36457948',
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def verifier_policy(name):
    """Named verifier-owned policies; producer metadata never selects a hash."""
    if name == 'original897':
        return dict(name=name, source_sha256=SOURCE_SHA, worker_sha256=None,
            executable_sha256=VERIFIER_EXECUTABLE_SHA, program_id=ORIGINAL_PROGRAM_ID,
            source=ARTIFACT_ROOT/'journal-frontier/journal-frontier-circuits.json',
            worker=None, executable=ARTIFACT_ROOT/'block-path/message-pair-verifier-only-v1/verify-message-batch')
    if name == 'guarded898':
        return dict(name=name, source_sha256=GUARDED_SOURCE_SHA, worker_sha256=GUARDED_WORKER_SHA,
            executable_sha256=GUARDED_VERIFIER_EXECUTABLE_SHA, program_id=GUARDED_PROGRAM_ID,
            source=ARTIFACT_ROOT/'block-path/corrected-guarded-source-v2/restricted-shanghai.json',
            worker=ARTIFACT_ROOT/'block-path/ecrecover-source-gate-v2/ecrecover-worker.json',
            executable=ARTIFACT_ROOT/'block-path/message-prefix-guarded-verifier-only-v1/verify-guarded-message-batch')
    raise ValueError('unknown fixed verifier policy')


def checked_modules():
    records = {}
    for name, expected in SOURCE_PINS.items():
        path = ROOT / name
        with path.open('rb') as stream:
            actual = hashlib.file_digest(stream, 'sha256').hexdigest()
        require(actual == expected, f'outer helper source mismatch: {name}')
        records[name] = actual
    # Imported only after checking their exact source, including PureKeccak.
    import audit_block_input as audit
    import derive_message_boundaries as accounting
    import eth_encoding as encoding
    import reconstruct_state_root as trie
    import verify_message_batch_run as bounded
    import outer_public_bytes as public_bytes
    import fixed_key_overlap_profile as overlap
    return audit, accounting, encoding, trie, bounded, public_bytes, overlap, records


def uint(value, bits, label):
    require(type(value) is int and 0 <= value < 2**bits, f'{label}: integer width')
    return value


def word256(words):
    require(isinstance(words, list) and len(words) == 4, 'four uint64 root limbs required')
    return sum(uint(word, 64, 'root limb') << (64 * i) for i, word in enumerate(words)).to_bytes(32, 'big')


def authenticate_block(bundle, audit, encoding):
    block, parent = bundle['block'], bundle['parent_header']
    require(encoding.number(block['number']) == 18884864 and bundle['chain_id'] == 1
        and encoding.number(parent['number']) == 18884863, 'fixed historical chain/block')
    require('0x' + audit.header_hash(block).hex() == block['hash'] == audit.BLOCK_HASH,
        'target header hash')
    require('0x' + audit.header_hash(parent).hex() == parent['hash'] == block['parentHash'], 'parent header/link')
    require(encoding.number(block['timestamp']) > encoding.number(parent['timestamp']), 'timestamp succession')
    gas, parent_gas = encoding.number(block['gasLimit']), encoding.number(parent['gasLimit'])
    require(gas >= 5000 and abs(gas - parent_gas) < parent_gas // 1024
        and encoding.number(block['gasUsed']) <= gas and block['uncles'] == [], 'header gas/ommers')
    fee, used, target = (encoding.number(parent['baseFeePerGas']), encoding.number(parent['gasUsed']), parent_gas // 2)
    expected = fee if used == target else fee + max(fee * (used-target) // target // 8, 1) if used > target else fee - fee * (target-used) // target // 8
    require(encoding.number(block['baseFeePerGas']) == expected, 'parent-derived base fee')
    entries = bundle['transactions']
    require(len(entries) == 30 and len(block['transactions']) == 30, 'exact signed transaction body')
    raw = []
    for i, entry in enumerate(entries):
        require(entry['index'] == i and encoding.number(entry['original_transaction']['transactionIndex']) == i
            and entry['original_transaction'] == block['transactions'][i], 'ordered transaction body')
        data = encoding.hex_bytes(entry['signed_envelope']['raw_signed_transaction'])
        require(data == encoding.signed_envelope(entry['original_transaction']), 'canonical body envelope')
        require('0x' + encoding.keccak(data).hex() == entry['original_transaction']['hash'], 'body envelope hash')
        raw.append(data)
    require(audit.indexed_root(raw) == encoding.hex_bytes(block['transactionsRoot'], 32), 'signed transactions trie root')
    return raw


def node_database(bundle, providers, prefix_length, audit, encoding, bounded):
    groups = []
    for key in ('parent_state_account_storage_proofs', 'expected_post_state_account_storage_proofs'):
        for proof in bundle[key].values():
            groups.append(proof['accountProof'])
            groups.extend(row['proof'] for row in proof['storageProof'])
    database = audit.NodeDatabase(groups)
    total_bytes = 0
    provenance = []
    for i in range(prefix_length):
        path = providers / f'transaction-{i:02}' / f'message-trie-inputs-{i:02}.json'
        raw = bounded.read(path, 16 << 20)
        total_bytes += len(raw)
        require(total_bytes <= 64 << 20, 'provider byte budget exceeded')
        data = json.loads(raw)
        require(data['schema_version'] == 2 and data['transaction_index'] == i
            and data['transaction_hash'] == bundle['transactions'][i]['original_transaction']['hash'], 'provider directory identity')
        # Deliberately ignore candidate_message, root labels, account fields,
        # storage observations, state deltas, clocks, handles and all flags.
        preimages = []
        for digest, node in data['nodes'].items():
            value = encoding.hex_bytes(node['rlp'])
            require('0x' + encoding.keccak(value).hex() == digest, 'provider node digest')
            preimages.append(node['rlp'])
        extra = audit.NodeDatabase([preimages])
        for digest, value in extra.nodes.items():
            require(digest not in database.nodes or database.nodes[digest] == value, 'node preimage collision')
            database.nodes[digest] = value
        require(len(database.nodes) <= 100000, 'provider node budget exceeded')
        provenance.append(dict(path=str(path.resolve()), sha256=hashlib.sha256(raw).hexdigest()))
    return database, provenance


def forward_prefix(bundle, signed_transactions, claims, database, accounting, encoding, trie):
    """Pure calculations; CLI calls ONLY after actual proof and signature checks."""
    require(len(signed_transactions) == 30 and 1 <= len(claims) <= 30, 'bounded contiguous prefix')
    current = encoding.hex_bytes(bundle['parent_header']['stateRoot'], 32)
    updater, cumulative, rows = trie.UpdatableTrie(database), 0, []
    block = bundle['block']
    base_fee, block_gas = encoding.number(block['baseFeePerGas']), encoding.number(block['gasLimit'])
    beneficiary = accounting.canonical_address(block['miner'])
    for i, claim in enumerate(claims):
        transaction = signed_transactions[i]
        require(transaction['index'] == i and transaction['chainId'] == 1
            and transaction['hash'] == bundle['transactions'][i]['original_transaction']['hash'], 'recovered transaction order')
        sender = accounting.canonical_address(transaction['from'])
        kind = uint(transaction['type'], 8, 'transaction type')
        require(kind in (0, 1, 2), 'historical transaction type')
        gas = uint(transaction['gas'], 64, 'transaction gas')
        nonce = uint(transaction['nonce'], 64, 'transaction nonce')
        value = int(transaction['value'], 16)
        require(0 <= value < 2**256, 'message value width')
        maximum = int(transaction['maximum_fee_per_gas'])
        require(0 <= maximum < 2**128 and maximum >= base_fee, 'decoded fee cap')
        if kind == 2:
            priority = int(transaction['priority_fee_per_gas'])
            require(0 <= priority <= maximum, 'decoded priority cap')
            price = base_fee + min(priority, maximum - base_fee)
        else:
            require(transaction['priority_fee_per_gas'] is None, 'legacy priority field')
            price = maximum
        intrinsic = accounting.intrinsic_gas(transaction)
        require(intrinsic <= gas < 2**32 and nonce < 2**64-1 and gas <= block_gas-cumulative, 'gas/nonce/pool admission')
        before = current
        sender_account = accounting.account_at(database, before, sender)
        require(sender_account['exists'] and sender_account['nonce'] == nonce
            and sender_account['code_hash'] == encoding.keccak(b''), 'authenticated sender nonce/code')
        maximum_cost = gas * maximum + value
        require(maximum_cost < 2**256 and sender_account['balance'] >= maximum_cost, 'full integer affordability')
        prepared, preparation = accounting.adjust_accounts(database, updater, before, {sender: -gas*price}, {sender: 1})
        require(word256(claim['old_root']) == prepared, 'computed prepayment root differs from proof claim')
        derived_admission = accounting.admission_for(bundle, transaction, i, price, gas-intrinsic)
        require(claim['admission'] == derived_admission, 'proof admission differs from signed transaction/context')
        summary = claim['expected']['summary']
        require(summary['status'] == 0, 'first outer accounting profile requires proof-bound success')
        unused = uint(summary['unused_gas'], 32, 'unused execution gas')
        require(unused <= gas-intrinsic, 'unused gas exceeds execution budget')
        bits = uint(summary['refund_bits'], 64, 'raw refund bits')
        refund = bits if bits < 2**63 else bits-2**64
        require(refund >= 0, 'negative raw refund outside initial profile')
        gross = gas-unused
        capped = min(refund, gross//5)
        charged = gross-capped
        require(0 <= charged <= gas and charged*price + (unused+capped)*price == gas*price, 'fee accounting identity')
        credits = {}
        accounting.add_delta(credits, sender, (unused+capped)*price)
        accounting.add_delta(credits, beneficiary, charged*(price-base_fee))
        message = word256(claim['new_root'])
        # Q is bound by the actual message proof. Only computed fee credits are
        # applied here, under lookups rooted at Q; never a reference state delta.
        current, settlement = accounting.adjust_accounts(database, updater, message, credits)
        cumulative += charged
        rows.append(dict(index=i, transaction_hash=transaction['hash'],
            before_root='0x'+before.hex(), prepared_root='0x'+prepared.hex(),
            message_root='0x'+message.hex(), settled_root='0x'+current.hex(),
            intrinsic_gas=intrinsic, effective_gas_price=price, unused_gas=unused,
            raw_refund=refund, capped_refund=capped, charged_gas=charged,
            cumulative_charged_gas=cumulative, preparation_changes=preparation, settlement_changes=settlement))
    if len(claims) == 30:
        require(cumulative == encoding.number(block['gasUsed']), 'complete transaction gas differs from header')
    return dict(transactions=rows, settled_prefix_root='0x'+current.hex(),
        cumulative_charged_gas=cumulative, new_trie_nodes=updater.new_nodes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('bundle', 'providers-dir', 'claims', 'counts', 'header', 'proof', 'signature-checker', 'byte-preimages', 'output'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--native-checker', type=Path)
    parser.add_argument('--verifier-policy', choices=('original897', 'guarded898'), default='original897')
    parser.add_argument('--source', type=Path)
    parser.add_argument('--worker', type=Path)
    parser.add_argument('--verifier', type=Path)
    args = parser.parse_args()
    policy = verifier_policy(args.verifier_policy)
    args.source = args.source or policy['source']
    args.verifier = args.verifier or policy['executable']
    if policy['worker_sha256'] is None:
        require(args.worker is None, 'original897 policy has no appended worker')
    else:
        args.worker = args.worker or policy['worker']
    # No signed-fields file, verification-result file or hash-override flag.
    require(SIGNATURE_EXECUTABLE_SHA is not None,
        'Signature-only helper is not built/pinned yet: outer accounting CLI is UNACCEPTING')
    audit, accounting, encoding, trie, bounded, public_bytes, overlap, sources = checked_modules()
    total_cap, reserve = 24 << 30, 512 << 20
    resource.setrlimit(resource.RLIMIT_AS, (reserve, total_cap))
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, bounded.cancel)
    bundle_raw = bounded.read(args.bundle, 64 << 20, BUNDLE_SHA)
    bundle = json.loads(bundle_raw)
    raw_transactions = authenticate_block(bundle, audit, encoding)
    inputs = {name: bounded.read(getattr(args, name), maximum) for name, maximum in bounded.LIMITS.items()}
    public_byte_raw = bounded.read(args.byte_preimages, 32 << 20)
    proposed = json.loads(inputs['claims'])
    require(1 <= len(proposed) <= 30 and [c['admission']['run'] for c in proposed]
        == [18884864*64+i for i in range(len(proposed))], 'exact contiguous prefix starts at transaction zero')
    executable_info = bounded.info(args.verifier, policy['executable_sha256'])
    bounded.info(args.signature_checker, SIGNATURE_EXECUTABLE_SHA)
    source_info = bounded.info(args.source, policy['source_sha256'])
    worker_info = bounded.info(args.worker, policy['worker_sha256']) if args.worker is not None else None
    output = args.output.resolve()
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'fresh HDD output required')
    output.mkdir(parents=True)
    paths = {}
    for name, raw in inputs.items():
        paths[name] = output/(name+('.bin' if name == 'proof' else '.json'))
        paths[name].write_bytes(raw)
    envelopes = output/'signed-envelopes.json'
    envelopes.write_bytes(bounded.json_bytes(['0x'+value.hex() for value in raw_transactions]))
    (output/'byte-preimages.json').write_bytes(public_byte_raw)
    manifest = dict(schema_version=1, completed=False, scope=__doc__, source_pins=sources,
        controller_source=bounded.info(__file__),
        verifier_policy=dict(name=policy['name'], source=source_info, worker=worker_info,
            executable=executable_info, program_id=policy['program_id']),
        executable_pins=dict(verifier=policy['executable_sha256'], signatures=SIGNATURE_EXECUTABLE_SHA, native=NATIVE_EXECUTABLE_SHA),
        bundle_sha256=BUNDLE_SHA, byte_preimages_sha256=hashlib.sha256(public_byte_raw).hexdigest(),
        input_sha256={name:hashlib.sha256(raw).hexdigest() for name,raw in inputs.items()}, runs=[])
    env = dict(os.environ, RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4')
    try:
        command = [str(args.verifier.resolve()), str(args.source.resolve())]
        if args.worker is not None:
            command.append(str(args.worker.resolve()))
        command.extend(str(paths[name]) for name in bounded.LIMITS)
        command.append(str(output/'verified'))
        bounded.run(command, output/'verify.log', 180, total_cap-reserve, env, manifest, output, 'actual_final_proof_verification')
        # Fresh directory + pinned actual verifier; no report/accepted flag read.
        proof_result = json.loads(bounded.read(output/'verified/verification.json', 1 << 20))
        require(proof_result['program_id'] == policy['program_id']
            and proof_result['source_sha256'] == policy['source_sha256']
            and proof_result.get('worker_sha256') == policy['worker_sha256'], 'trusted verifier fixed-policy output binding')
        for name, raw in inputs.items():
            require(proof_result['input_sha256'][name] == hashlib.sha256(raw).hexdigest(), 'actual verifier input binding')
        claim_raw = bounded.read(output/'verified/verified-claims.json', 16 << 20)
        require(hashlib.sha256(claim_raw).hexdigest() == proof_result['verified_claims_sha256'], 'verified canonical claim output binding')
        bounded.info(output/'verified/verified-statement.json', proof_result['verified_statement_sha256'])
        bounded.info(output/'verified/canonical-counts.json', proof_result['canonical_counts_sha256'])
        claims = json.loads(claim_raw)
        require(1 <= len(claims) <= 30 and [c['admission']['run'] for c in claims]
            == [18884864*64+i for i in range(len(claims))], 'verified canonical contiguous prefix order')
        overlap_check = dict(applied=False,
            scope='Legacy original897 policy is explicitly outside the guarded fixed-key count domain')
        if policy['name'] == 'guarded898':
            # Only the actual final verifier's canonical, digest-bound statement
            # is authority here. Supplied per-message tables are never inspected.
            statement_raw = bounded.read(output/'verified/verified-statement.json',
                16 << 20, proof_result['verified_statement_sha256'])
            statement = json.loads(statement_raw)
            require(isinstance(statement, dict), 'verified statement must be an object')
            fixed_counts = dict(source_sha256=GUARDED_SOURCE_SHA,
                worker_sha256=GUARDED_WORKER_SHA, program_id=GUARDED_PROGRAM_ID,
                statement_counts=statement['counts'])
            overlap.check_statement_counts(**fixed_counts)
            if len(claims) == 30:
                overlap.check_full_historical_target(**fixed_counts, claims=claims)
            overlap_check = dict(applied=True,
                scope='Additional predicate conjoined with actual guarded final verification; no fork-refinement claim',
                statement_sha256=proof_result['verified_statement_sha256'],
                aggregate_count_width=len(statement['counts']),
                required_zero_components=len(overlap.ZERO_COMPONENTS),
                full_historical_target_checked=len(claims) == 30,
                per_message_decomposition_used=False)
        manifest['fixed_key_overlap'] = overlap_check
        manifest['verified_outputs'] = {path.name: bounded.info(path) for path in (output/'verified').iterdir()}
        signature_output = output/'recovered-transactions.json'
        bounded.run([str(args.signature_checker.resolve()), str(envelopes), str(signature_output)],
            output/'signatures.log', 180, total_cap-reserve, env, manifest, output, 'actual_transaction_signature_recovery')
        signed = json.loads(signature_output.read_bytes())
        require(signed['input_sha256'] == bounded.info(envelopes)['sha256'], 'signature input binding')
        manifest['signature_output'] = bounded.info(signature_output)
        native_rows, native_runs = public_bytes.native_obligations(claims)
        if policy['worker_sha256'] is not None:
            native_raw = bounded.read(output/'verified/pending-native-receipts.json', 4 << 20)
            require(hashlib.sha256(native_raw).hexdigest() == proof_result['pending_native_receipts_sha256']
                and json.loads(native_raw) == native_rows
                and proof_result['pending_native_checks'] == len(native_rows)
                and proof_result['native_crypto_verified'] is False, 'canonical verified native output binding')
        else:
            require(not native_rows and proof_result['pending_native_checks'] == 0, 'original policy cannot emit native receipts')
            native_raw = bounded.json_bytes(native_rows)
        native_input = output/'public-native-receipts.json'
        # Guarded rows are the exact canonical bytes exported by the final
        # verifier, cross-checked against its canonical claims, not host rows.
        native_input.write_bytes(native_raw)
        if native_rows:
            require(NATIVE_EXECUTABLE_SHA is not None and args.native_checker is not None,
                'Nonempty public native obligations need a reviewed/pinned actual checker')
            bounded.info(args.native_checker, NATIVE_EXECUTABLE_SHA)
            native_output = output/'native-crypto.json'
            command = [str(args.native_checker.resolve()), '--input', str(native_input),
                '--expected-count', str(len(native_rows)), '--output', str(native_output)]
            for run in native_runs:
                command.extend(['--run', str(run)])
            bounded.run(command, output/'native.log', 180, total_cap-reserve, env, manifest, output, 'actual_public_native_crypto')
            native_report = json.loads(native_output.read_bytes())
            require(native_report['input_sha256'] == bounded.info(native_input)['sha256']
                and native_report['checked_count'] == len(native_rows), 'native public input binding')
            manifest['native_crypto_output'] = bounded.info(native_output)
        database, provider_info = node_database(bundle, args.providers_dir, len(claims), audit, encoding, bounded)
        result = forward_prefix(bundle, signed['transactions'], claims, database, accounting, encoding, trie)
        receipts = public_bytes.receipt_commitments(bundle, signed['transactions'], claims, result,
            json.loads(public_byte_raw), encoding, audit)
        withdrawals = public_bytes.withdrawal_completion(bundle, claims, result, database,
            encoding, audit, trie, accounting.apply_withdrawals)
        byte_result = dict(verified_claims_sha256=hashlib.sha256(claim_raw).hexdigest(),
            receipt_commitments=receipts, withdrawals=withdrawals,
            verified_public_native_receipts=len(native_rows), native_cryptography_performed=bool(native_rows),
            public_native_input_sha256=bounded.info(native_input)['sha256'], full_block_accepted=False)
        bounded.atomic_json(output/'public-byte-completion.json', byte_result)
        result.update(scope='Conditional accounting/public-byte checks of proof-verified historical prefix; NOT block acceptance',
            verifier_policy=policy['name'], verified_program_id=policy['program_id'],
            fixed_key_overlap=overlap_check,
            verified_claims_sha256=hashlib.sha256(claim_raw).hexdigest(), prefix_length=len(claims),
            verified_public_native_receipts=len(native_rows), receipts_bloom_verified=receipts['full_receipt_header_checked'],
            withdrawals_applied=withdrawals['withdrawals_applied'], final_state_root_checked=withdrawals['final_state_root_checked'],
            full_block_accepted=False, fork_semantic_refinement_verified=False,
            missing=['historical source semantic compatibility','remaining fork/header checks','parent consensus authentication']
                + (['full 30-message coverage','complete receipt/bloom/gas commitments','withdrawals/final state root']
                    if len(claims) < 30 else []))
        bounded.atomic_json(output/'forward-accounting.json', result)
        manifest.update(completed=True, providers=provider_info,
            result_sha256=bounded.info(output/'forward-accounting.json')['sha256'],
            public_bytes_sha256=bounded.info(output/'public-byte-completion.json')['sha256'])
    except BaseException as error:
        manifest['failure'] = dict(type=type(error).__name__, message=str(error))
        raise
    finally:
        manifest.pop('active', None)
        manifest['all_started_children_reaped'] = True
        bounded.atomic_json(output/'outer-manifest.json', manifest)


if __name__ == '__main__':
    main()
