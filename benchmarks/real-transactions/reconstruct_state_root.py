#!/usr/bin/env python3
"""Apply host replay changes to an authenticated sparse MPT; check the whole root."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from audit_block_input import (BUNDLE_SHA256, EMPTY_CODE_HASH, EMPTY_TRIE_ROOT,
    NodeDatabase, compact_path, decode_rlp, encode_path, nibbles, require)
from eth_encoding import hex_bytes, keccak, number, rlp


class UpdatableTrie:
    """Persistent canonical MPT updates, retaining unopened hash references."""
    def __init__(self, database):
        self.database = database
        self.new_nodes = 0

    def resolve(self, reference):
        if isinstance(reference, list):
            require(len(rlp(reference)) < 32, 'oversized inline MPT child')
            node = reference
        else:
            require(isinstance(reference, bytes), 'MPT child reference type')
            if reference in (b'', EMPTY_TRIE_ROOT):
                return None
            require(len(reference) == 32 and reference in self.database.nodes,
                    'sparse update needs a missing proof node')
            node = self.database.nodes[reference][1]
        require(isinstance(node, list) and len(node) in (2, 17), 'MPT node arity')
        return node

    def store(self, node):
        raw = rlp(node)
        if len(raw) < 32:
            return node
        digest = keccak(raw)
        if digest not in self.database.nodes:
            self.database.nodes[digest] = (raw, node)
            self.new_nodes += 1
        else:
            require(self.database.nodes[digest][0] == raw, 'MPT node hash collision')
        return digest

    def attach(self, path, reference):
        """Prefix a child, coalescing an extension with a short child node."""
        if not path:
            return reference
        child = self.resolve(reference)
        if child is None:
            return b''
        if len(child) == 2:
            leaf, suffix = compact_path(child[0])
            return self.store([encode_path(tuple(path) + suffix, leaf), child[1]])
        return self.store([encode_path(path, False), reference])

    def normalize_branch(self, branch):
        occupied = [index for index in range(16) if branch[index] != b'']
        if branch[16] != b'':
            return self.store(branch) if occupied else self.store([encode_path((), True), branch[16]])
        if not occupied:
            return b''
        if len(occupied) == 1:
            index = occupied[0]
            return self.attach((index,), branch[index])
        return self.store(branch)

    def update(self, reference, path, value):
        node = self.resolve(reference)
        if node is None:
            return b'' if value is None else self.store([encode_path(path, True), value])
        if len(node) == 17:
            branch = list(node)
            if path:
                branch[path[0]] = self.update(branch[path[0]], path[1:], value)
            else:
                branch[16] = b'' if value is None else value
            return self.normalize_branch(branch)
        leaf, suffix = compact_path(node[0])
        common = 0
        while common < min(len(path), len(suffix)) and path[common] == suffix[common]:
            common += 1
        if common == len(suffix):
            if not leaf:
                return self.attach(suffix, self.update(node[1], path[common:], value))
            if common == len(path):
                return b'' if value is None else self.store([node[0], value])
        if value is None:
            return reference  # A proven nonmember is unchanged by deletion.
        branch = [b''] * 17
        old_tail, new_tail = suffix[common:], path[common:]
        if not old_tail:
            require(leaf, 'extension split with no suffix')
            branch[16] = node[1]
        elif leaf:
            branch[old_tail[0]] = self.store([encode_path(old_tail[1:], True), node[1]])
        else:
            branch[old_tail[0]] = node[1] if len(old_tail) == 1 else self.store([encode_path(old_tail[1:], False), node[1]])
        if not new_tail:
            branch[16] = value
        else:
            branch[new_tail[0]] = self.store([encode_path(new_tail[1:], True), value])
        return self.attach(suffix[:common], self.store(branch))

    def write(self, root, key, value):
        require(value is None or isinstance(value, bytes) and value, 'empty MPT value must be deletion')
        result = self.update(root, nibbles(key), value)
        if result == b'':
            return EMPTY_TRIE_ROOT
        if isinstance(result, list):
            raw = rlp(result)
            digest = keccak(raw)
            self.database.nodes[digest] = (raw, result)
            return digest
        return result


def apply_account_changes(database, updater, initial_root, accounts):
    current, slots, deleted, reset = initial_root, 0, 0, 0
    for address, account in sorted(accounts.items()):
        key = keccak(hex_bytes(address, 20))
        old_value = database.lookup(initial_root, key)
        old = decode_rlp(old_value) if old_value is not None else None
        require(old is None or isinstance(old, list) and len(old) == 4, 'parent account leaf encoding')
        require(isinstance(account['exists'], bool) and isinstance(account['storage_reset'], bool), 'account flags')
        nonce, balance = number(account['nonce']), number(account['balance'])
        code_hash = hex_bytes(account['code_hash'], 32)
        require(0 <= nonce < 2**64 and 0 <= balance < 2**256, 'final account integer range')
        if not account['exists']:
            require(nonce == balance == 0 and code_hash == EMPTY_CODE_HASH, 'deleted account final fields')
            require(not any(number(value) for value in account['storage_changes'].values()), 'deleted account nonzero storage')
            current = updater.write(current, key, None)
            deleted += 1
            continue
        storage_root = EMPTY_TRIE_ROOT if old is None or account['storage_reset'] else old[2]
        require(isinstance(storage_root, bytes) and len(storage_root) == 32, 'parent storage root width')
        reset += int(account['storage_reset'])
        for slot, encoded_value in sorted(account['storage_changes'].items()):
            slot_key, value = hex_bytes(slot, 32), number(encoded_value)
            require(0 <= value < 2**256, 'final storage integer range')
            storage_root = updater.write(storage_root, keccak(slot_key), None if value == 0 else rlp(value))
            slots += 1
        encoded_account = rlp([nonce, balance, storage_root, code_hash])
        current = updater.write(current, key, encoded_account)
    return current, dict(accounts=len(accounts), storage_writes=slots, deleted_accounts=deleted, storage_resets=reset)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--changes', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    raw = args.bundle.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == BUNDLE_SHA256, 'unexpected source bundle hash')
    bundle, changes = json.loads(raw), json.loads(args.changes.read_bytes())
    parent_root = hex_bytes(bundle['parent_header']['stateRoot'], 32)
    target_root = hex_bytes(bundle['block']['stateRoot'], 32)
    require(changes['schema_version'] == 1 and changes['bundle_sha256'] == BUNDLE_SHA256,
            'changes schema or source mismatch')
    require(hex_bytes(changes['parent_state_root'], 32) == parent_root and
            hex_bytes(changes['target_state_root'], 32) == target_root, 'changes root endpoints')
    groups = []
    for records in (bundle['parent_state_account_storage_proofs'], bundle['expected_post_state_account_storage_proofs']):
        for proof in records.values():
            groups.append(proof['accountProof'])
            groups.extend(item['proof'] for item in proof['storageProof'])
    database = NodeDatabase(groups)
    updater = UpdatableTrie(database)
    current, counts = apply_account_changes(database, updater, parent_root, changes['accounts'])
    require(current == target_root, 'reconstructed full state root differs from target header')
    project = Path(__file__).resolve().parents[2]
    report = dict(schema_version=1, source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, text=True).strip(),
        bundle_sha256=BUNDLE_SHA256, changes_sha256=hashlib.sha256(args.changes.read_bytes()).hexdigest(),
        parent_state_root='0x' + parent_root.hex(), target_state_root='0x' + target_root.hex(),
        reconstructed_state_root='0x' + current.hex(), **counts, newly_encoded_hashed_nodes=updater.new_nodes,
        verified='full sparse MPT update, preserving every unopened subtree hash',
        not_verified='correctness of host execution or its derivation of changes; no Zoltraak proof')
    require(not args.output.exists(), 'fresh output file required')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report))


if __name__ == '__main__':
    main()
