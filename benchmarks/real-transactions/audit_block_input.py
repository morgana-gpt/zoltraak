#!/usr/bin/env python3
"""Authenticate the pinned Shanghai replay inputs; not a block state-transition verifier."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time

from eth_encoding import hex_bytes, integer_bytes, keccak, number, rlp, signed_envelope

BUNDLE_SHA256 = '93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad'
BLOCK_HASH = '0x856a86b8144c68fe2888298ceec7c156a338aac13d92d5e3c2460ca49793ed69'
EMPTY_TRIE_ROOT = keccak(rlp(b''))
EMPTY_CODE_HASH = keccak(b'')


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha256(raw):
    return hashlib.sha256(raw).hexdigest()


def decode_rlp(raw):
    """Decode canonical RLP without accepting a suffix or nonminimal lengths."""
    def item(offset, boundary, depth):
        require(depth < 128 and offset < boundary, 'RLP depth/bounds')
        tag = raw[offset]
        if tag < 0x80:
            return raw[offset:offset + 1], offset + 1
        is_list = tag >= 0xc0
        short_base, long_base = (0xc0, 0xf7) if is_list else (0x80, 0xb7)
        if tag <= long_base:
            length, start = tag - short_base, offset + 1
        else:
            size = tag - long_base
            require(offset + 1 + size <= boundary and raw[offset + 1] != 0, 'RLP length encoding')
            length = int.from_bytes(raw[offset + 1:offset + 1 + size], 'big')
            require(length >= 56, 'RLP long form for short payload')
            start = offset + 1 + size
        end = start + length
        require(end <= boundary, 'RLP payload exceeds containing list')
        if not is_list:
            require(length != 1 or raw[start] >= 0x80, 'RLP noncanonical single byte')
            return raw[start:end], end
        result = []
        while start < end:
            value, start = item(start, end, depth + 1)
            result.append(value)
        require(start == end, 'RLP list boundary')
        return result, end

    decoded, end = item(0, len(raw), 0)
    require(end == len(raw) and rlp(decoded) == raw, 'RLP trailing data or noncanonical encoding')
    return decoded


def nibbles(raw):
    return tuple(n for byte in raw for n in (byte >> 4, byte & 15))


def compact_path(raw):
    require(isinstance(raw, bytes) and raw, 'MPT missing compact path')
    path = nibbles(raw)
    flag = path[0]
    require(flag <= 3, 'MPT compact path flag')
    odd, leaf = bool(flag & 1), bool(flag & 2)
    require(odd or path[1] == 0, 'MPT compact path even padding')
    suffix = path[1:] if odd else path[2:]
    require(leaf or suffix, 'MPT empty extension')
    return leaf, suffix


def encode_path(path, leaf):
    prefix = ((2 if leaf else 0) + (len(path) % 2),)
    data = prefix + (() if len(path) % 2 else (0,)) + tuple(path)
    return bytes(16 * data[i] + data[i + 1] for i in range(0, len(data), 2))


class NodeDatabase:
    def __init__(self, proof_groups):
        self.nodes, seen = {}, set()
        self.supplied_nodes = 0
        for proof in proof_groups:
            for encoded in proof:
                self.supplied_nodes += 1
                raw = hex_bytes(encoded)
                if raw in seen:
                    continue
                seen.add(raw)
                decoded = decode_rlp(raw)
                require(isinstance(decoded, list) and len(decoded) in (2, 17), 'MPT node arity')
                digest = keccak(raw)
                require(digest not in self.nodes or self.nodes[digest][0] == raw, 'MPT node hash collision')
                self.nodes[digest] = (raw, decoded)

    def lookup(self, root, key):
        remaining, reference = nibbles(key), root
        for _ in range(130):
            if isinstance(reference, list):
                require(len(rlp(reference)) < 32, 'MPT oversized inline child')
                node = reference
            else:
                require(isinstance(reference, bytes), 'MPT child reference type')
                if reference == b'' or reference == EMPTY_TRIE_ROOT:
                    return None
                require(len(reference) == 32, 'MPT nonhash byte-string reference')
                require(reference in self.nodes, 'MPT proof missing a required node')
                node = self.nodes[reference][1]
            if len(node) == 17:
                require(isinstance(node[16], bytes), 'MPT branch terminal type')
                if not remaining:
                    return node[16] or None
                reference, remaining = node[remaining[0]], remaining[1:]
                continue
            leaf, path = compact_path(node[0])
            if remaining[:len(path)] != path:
                return None
            remaining = remaining[len(path):]
            if leaf:
                require(isinstance(node[1], bytes) and node[1], 'MPT empty/nonbyte leaf value')
                return node[1] if not remaining else None
            reference = node[1]
        raise ValueError('MPT proof traversal does not terminate')


def indexed_root(values):
    """Canonical indexed MPT used by EL transactions and withdrawals."""
    if not values:
        return EMPTY_TRIE_ROOT
    entries = [(nibbles(rlp(index)), value) for index, value in enumerate(values)]

    def child(node):
        encoded = rlp(node)
        return node if len(encoded) < 32 else keccak(encoded)

    def build(items):
        if len(items) == 1:
            key, value = items[0]
            return [encode_path(key, True), value]
        common = 0
        while all(len(key) > common and key[common] == items[0][0][common] for key, _ in items):
            common += 1
        if common:
            return [encode_path(items[0][0][:common], False), child(build([(key[common:], value) for key, value in items]))]
        branch = [b''] * 17
        for digit in range(16):
            group = [(key[1:], value) for key, value in items if key and key[0] == digit]
            if group:
                branch[digit] = child(build(group))
        terminal = [value for key, value in items if not key]
        require(len(terminal) <= 1, 'MPT duplicate indexed key')
        branch[16] = terminal[0] if terminal else b''
        return branch

    return keccak(rlp(build(entries)))


def header_hash(header):
    widths = {'parentHash': 32, 'sha3Uncles': 32, 'miner': 20, 'stateRoot': 32,
              'transactionsRoot': 32, 'receiptsRoot': 32, 'logsBloom': 256,
              'mixHash': 32, 'nonce': 8, 'withdrawalsRoot': 32}
    fields = ['parentHash', 'sha3Uncles', 'miner', 'stateRoot', 'transactionsRoot',
              'receiptsRoot', 'logsBloom', 'difficulty', 'number', 'gasLimit',
              'gasUsed', 'timestamp', 'extraData', 'mixHash', 'nonce',
              'baseFeePerGas', 'withdrawalsRoot']
    values = [hex_bytes(header[name], widths[name]) if name in widths else
              hex_bytes(header[name]) if name == 'extraData' else integer_bytes(header[name])
              for name in fields]
    require(len(values[12]) <= 32, 'header extraData exceeds 32 bytes')
    require(keccak(rlp([])) == values[1] and number(header['difficulty']) == 0 and values[14] == bytes(8),
            'post-merge ommers/difficulty/nonce')
    return keccak(rlp(values))


def authenticate_accounts(records, root, database, parent_codes, require_codes):
    result, slots, absent = {}, 0, 0
    for address, proof in records.items():
        raw_address = hex_bytes(address, 20)
        require(hex_bytes(proof['address'], 20) == raw_address, 'account proof address mismatch')
        value = database.lookup(root, keccak(raw_address))
        exists = value is not None
        nonce, balance = number(proof['nonce']), number(proof['balance'])
        require(0 <= nonce < 2**64 and 0 <= balance < 2**256, 'account integer range')
        if exists:
            storage_root, code_hash = hex_bytes(proof['storageHash'], 32), hex_bytes(proof['codeHash'], 32)
            require(value == rlp([nonce, balance, storage_root, code_hash]), 'account leaf differs from RPC fields')
            decode_rlp(value)
        else:
            absent += 1
            require(nonce == balance == 0, 'absent account has nonzero RPC nonce/balance')
            storage_root, code_hash = EMPTY_TRIE_ROOT, EMPTY_CODE_HASH
        if require_codes:
            require(code_hash in parent_codes, 'authenticated parent code hash has no supplied bytes')
        storage = {}
        for item in proof['storageProof']:
            slot, expected = number(item['key']), number(item['value'])
            require(0 <= slot < 2**256 and 0 <= expected < 2**256, 'storage integer range')
            actual = database.lookup(storage_root, keccak(slot.to_bytes(32, 'big')))
            require(actual == (None if expected == 0 else rlp(expected)), 'storage leaf differs from RPC value')
            key = '0x' + slot.to_bytes(32, 'big').hex()
            require(key not in storage or storage[key] == hex(expected), 'conflicting duplicate storage slot')
            storage[key] = hex(expected)
            slots += 1
        result['0x' + raw_address.hex()] = dict(exists=exists, nonce=hex(nonce), balance=hex(balance),
            code_hash='0x' + code_hash.hex(), storage_root='0x' + storage_root.hex(),
            storage_empty_authenticated=storage_root == EMPTY_TRIE_ROOT, storage=storage)
    return result, dict(accounts=len(result), absent_accounts=absent, storage_proofs=slots)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    raw = args.bundle.read_bytes()
    require(sha256(raw) == BUNDLE_SHA256, 'unexpected source bundle hash')
    bundle = json.loads(raw)
    root = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    require(not output.exists() and root not in output.parents and output != root, 'fresh external output required')
    output.mkdir(parents=True)
    started = time.monotonic()
    block, parent = bundle['block'], bundle['parent_header']
    require(number(block['number']) == 18884864 and bundle['chain_id'] == 1, 'wrong target chain/block')
    require('0x' + header_hash(block).hex() == block['hash'] == BLOCK_HASH, 'block header hash')
    require('0x' + header_hash(parent).hex() == parent['hash'] == block['parentHash'], 'parent header hash/link')
    require(number(block['number']) == number(parent['number']) + 1, 'block number succession')
    require(number(block['timestamp']) > number(parent['timestamp']), 'block timestamp succession')
    gas_limit, parent_gas = number(block['gasLimit']), number(parent['gasLimit'])
    require(gas_limit >= 5000 and abs(gas_limit - parent_gas) < parent_gas // 1024, 'block gas-limit change')
    require(number(block['gasUsed']) <= gas_limit and block['uncles'] == [], 'block gas/ommers body')
    fee, used, target = number(parent['baseFeePerGas']), number(parent['gasUsed']), parent_gas // 2
    expected_fee = fee if used == target else fee + max(fee * (used - target) // target // 8, 1) if used > target else fee - fee * (target - used) // target // 8
    require(number(block['baseFeePerGas']) == expected_fee, 'EIP-1559 parent-derived base fee')
    transactions = []
    for index, entry in enumerate(bundle['transactions']):
        transaction = entry['original_transaction']
        require(entry['index'] == index == number(transaction['transactionIndex']), 'transaction ordering')
        encoded = signed_envelope(transaction)
        require('0x' + keccak(encoded).hex() == transaction['hash'] == entry['signed_envelope']['transaction_hash'], 'transaction envelope hash')
        require(encoded == hex_bytes(entry['signed_envelope']['raw_signed_transaction']), 'transaction raw bytes mismatch')
        transactions.append(encoded)
    require(len(transactions) == 30 and indexed_root(transactions) == hex_bytes(block['transactionsRoot'], 32), 'transactions trie root')
    withdrawals = []
    for item in block['withdrawals']:
        values = [number(item['index']), number(item['validatorIndex']), hex_bytes(item['address'], 20), number(item['amount'])]
        require(all(0 <= values[i] < 2**64 for i in (0, 1, 3)), 'withdrawal integer range')
        withdrawals.append(rlp(values))
    require(len(withdrawals) == 16 and indexed_root(withdrawals) == hex_bytes(block['withdrawalsRoot'], 32), 'withdrawals indexed-MPT root')
    codes = {}
    for digest, code in bundle['code_by_keccak256'].items():
        encoded = hex_bytes(code)
        key = hex_bytes(digest, 32)
        require(keccak(encoded) == key, 'code blob hash mismatch')
        codes[key] = encoded
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(item['proof'] for item in proof['storageProof'])
    database = NodeDatabase(groups)
    parent_root, target_root = hex_bytes(parent['stateRoot'], 32), hex_bytes(block['stateRoot'], 32)
    accounts, parent_counts = authenticate_accounts(bundle['parent_state_account_storage_proofs'], parent_root, database, codes, True)
    _, post_counts = authenticate_accounts(bundle['expected_post_state_account_storage_proofs'], target_root, database, codes, False)
    source_commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
    facts = dict(schema_version=1, bundle_sha256=BUNDLE_SHA256, parent_state_root='0x' + parent_root.hex(),
        target_state_root='0x' + target_root.hex(), accounts=accounts, bytecode_hashes_verified=True,
        account_storage_proofs_verified=True, audit_source_commit=source_commit)
    facts_path = output / 'authenticated-parent.json'
    facts_path.write_text(json.dumps(facts, sort_keys=True, separators=(',', ':')) + '\n')
    report = dict(scope=__doc__, source_commit=source_commit, bundle_sha256=BUNDLE_SHA256,
        block_hash=BLOCK_HASH, fork='Shanghai', transactions=len(transactions), withdrawals=len(withdrawals),
        parent=parent_counts, target=post_counts, code_blobs=len(codes),
        supplied_proof_nodes=database.supplied_nodes, unique_proof_nodes=len(database.nodes),
        verified=['canonical_header_hashes', 'parent_header_link', 'header_number_timestamp_gas_limit',
            'parent_derived_base_fee', 'transaction_envelope_hashes', 'transactions_root', 'withdrawals_root',
            'parent_account_storage_membership', 'target_account_storage_membership', 'parent_code_bytes'],
        not_verified=['signature_sender_recovery', 'transaction_admission_execution_fees', 'receipt_root_logs_bloom',
            'state_root_transition_unchanged_frontier', 'withdrawal_balance_updates', 'consensus_validation'],
        authenticated_parent_sha256=sha256(facts_path.read_bytes()), elapsed_seconds=time.monotonic() - started,
        no_full_block_validation_claim=True, host_facts_are_not_general_verifier_authority=True)
    (output / 'audit.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
