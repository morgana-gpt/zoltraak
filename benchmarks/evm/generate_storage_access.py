"""Build explicit, authenticated storage-access benchmark plans.

Requires eth-hash, trie and rlp. The finite opcode recipes below are witness
advice; acceptance is the existing component library and MessagePlan validator.
"""
import argparse
import ast
import collections
import copy
import json
import subprocess
from pathlib import Path

from eth_hash.auto import keccak
from trie import HexaryTrie
import rlp
from storage_fixture_trace import Trace, limbs, word, digest, mem, kv, key, ts, value, flag, LAST

TARGET = 777
CALLER = 456
GAS = 1_000_000
EMPTY_STORAGE = keccak(b"\x80")
EMPTY_CODE = keccak(b"")
PROGRAM_ID = "Digest([64, 70, 39, 235, 30, 12, 163, 169, 210, 166, 45, 195, 253, 74, 23, 217, 21, 200, 190, 167, 78, 213, 232, 235, 181, 124, 221, 89, 138, 109, 145, 31])"
NAMES = {"opcode_family_push_variant_1": "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_variant_1",
         "opcode_family_push_variant_2": "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_variant_2"}
HEAD_RECEIVERS = {"root_settle_success", "root_settle_failure", "opcode_SLOAD_0x54_variant_2",
                  "opcode_SSTORE_0x55_variant_1", "opcode_SSTORE_0x55_variant_2"}


def number(record):
    return sum(limb << (64 * i) for i, limb in enumerate(value(record)))


def hot_arguments(control):
    return [control[2], control[4], control[5], control[3], control[6], control[7], control[8], control[9]]


class StorageTrace(Trace):
    def __init__(self, *args):
        super().__init__(*args)
        self.frontier = 0

    def apply(self, result, scanner=False):
        super().apply(result, scanner)
        for message in result["sends"]:
            if message[0] == 21:
                self.frontier, self.head = message[2:4]

    def run(self, component, arguments, *args, **kwargs):
        component = NAMES.get(component, component)
        if component in HEAD_RECEIVERS:
            arguments = arguments + [self.frontier]
        return super().run(component, arguments, *args, **kwargs)

    def code_word(self, control):
        return self.memory(5, control[5], control[6] // 32)

    def stack_word(self, control, depth):
        return self.memory(3, control[4], control[8] - 1 - depth)

    def push(self, control):
        opcode = control[1]
        assert 0x60 <= opcode <= 0x7f
        width = (opcode & 31) + 1
        first = self.code_word(control)
        prior = self.memory(3, control[4], control[8])
        direct = control[6] % 32 + width <= 31 and control[6] + width < control[9]
        second = [1, 5, control[5], control[6] // 32 + 1, 0, 0, 0, 0, 0] if direct else self.memory(5, control[5], control[6] // 32 + 1)
        arguments = hot_arguments(control) + value(first) + value(second) + value(prior)
        arguments += [ts(first), ts(second), ts(prior), 0, control[10], opcode]
        return flag(self.run("opcode_family_push_variant_" + str(1 if direct else 2), arguments), 2)

    def pop(self, control):
        code = self.code_word(control)
        arguments = hot_arguments(control) + value(code) + [0] * 4
        arguments += [0, ts(code), 0, control[10], 0]
        return flag(self.run("opcode_POP_0x50_variant_1", arguments), 2)

    def load(self, control):
        slot = self.stack_word(control, 0)
        context = self.memory(4, control[4], 0x102)
        owner = number(context) & ((1 << 160) - 1)
        current = self.kval(11, owner, number(slot))
        warmth = self.kval(13, owner, number(slot))
        code = self.code_word(control)
        cold = number(warmth) == 0
        journal_timestamp = ts(self.memory(8, self.runid, self.head)) if cold else 0
        arguments = hot_arguments(control) + value(code) + value(slot) + [0] * 4 + value(context) + value(current) + [0] * 12
        arguments += [ts(slot), 0, ts(context), ts(current), journal_timestamp, ts(code), 0,
                      control[10], self.head, ts(warmth), number(warmth)]
        assert len(arguments) == 51
        return flag(self.run("opcode_SLOAD_0x54_variant_" + str(2 if cold else 1), arguments), 2)

    def store(self, control):
        slot = self.stack_word(control, 0)
        proposed = self.stack_word(control, 1)
        context = self.memory(4, control[4], 0x102)
        owner = number(context) & ((1 << 160) - 1)
        current = self.kval(11, owner, number(slot))
        original = self.kval(15, owner, number(slot))
        warmth = self.kval(13, owner, number(slot))
        refund = self.memory(4, control[4], 0x103)
        code = self.code_word(control)
        cold = number(warmth) == 0
        cold_timestamp = ts(self.memory(8, self.runid, self.head)) if cold else 0
        store_timestamp = ts(self.memory(8, self.runid, self.head + int(cold)))
        arguments = hot_arguments(control) + value(code) + value(slot) + value(proposed) + value(context) + value(current) + value(original) + [0] * 24
        arguments += [ts(slot), ts(proposed), ts(context), ts(current), ts(original), ts(warmth),
                      cold_timestamp, store_timestamp, number(refund), ts(refund), ts(code), 0,
                      control[10], self.head, number(warmth)]
        assert len(arguments) == 71
        return flag(self.run("opcode_SSTORE_0x55_variant_" + str(2 if cold else 1), arguments), 2)

    def store_output(self, control):
        offset = self.stack_word(control, 0)
        content = self.stack_word(control, 1)
        prior = self.memory(0, control[4], 0)
        code = self.code_word(control)
        assert number(offset) == 0 and control[10] == 0
        arguments = hot_arguments(control) + value(code) + value(offset) + value(content) + value(prior) + [0] * 4
        arguments += [ts(offset), ts(content), ts(prior), 0, ts(code), 0, 0, control[7] - 6]
        return flag(self.run("opcode_MSTORE_0x52_variant_3", arguments), 2)

    def return_output(self, control):
        offset = self.stack_word(control, 0)
        size = self.stack_word(control, 1)
        assert number(offset) == 0 and number(size) == 32 and control[10] == 1
        arguments = hot_arguments(control) + value(offset) + value(size) + [ts(offset), ts(size), 1, 0, 0, 0]
        return flag(self.run("opcode_RETURN_0xF3_variant_2", arguments), 16)


def api(trace, operation, job, suffix):
    tag = trace.label + ":" + suffix
    result = trace.rpc(op=operation, job=job, tag=tag)
    assert "error" not in result, (operation, result)
    trace.history.append(dict(name=operation, job=job, tag=tag))
    if operation == "accounts":
        trace.traversal_messages = dict(sends=result["sends"], receives=result["receives"])
        trace.traversal_visits = result["visits"]
    return result["report"]


def close_declarations(trace):
    for name, arguments, tag, owner, index, first in trace.scans:
        revised = arguments[:]
        revised[12] = ts(trace.memory(5, owner, index))
        revised[13] = ts(trace.memory(1, owner, index))
        revised[14] = ts(trace.memory(7, owner, 0)) if first else 0
        trace.run(name, revised, tag, apply=False)
    for _, namespace, run, owner, limit, last in trace.demands:
        rows = sorted((record for identity, record in trace.current.items()
                       if len(record) == 9 and record[1:3] == [namespace, owner] and identity in trace.fresh), key=lambda row: row[3])
        declaration_job = dict(run=run, namespace=namespace, owner=owner, limit=limit,
                               final_clock=last, words=[dict(index=row[3], timestamp=ts(row), value=value(row)) for row in rows])
        api(trace, "scratch", declaration_job, "scratch:" + str(namespace) + ":" + str(owner))
        trace.declared.update(key(row) for row in rows)
    indices = sorted({record[3] for record in trace.current.values() if len(record) == 9 and record[1] in (8, 9, 10)})
    cursor = 0
    for start in range(0, len(indices), 8):
        batch = indices[start:start + 8]
        arguments = [trace.runid, cursor, 100, LAST]
        for index in batch:
            cells = [trace.memory(namespace, trace.runid, index) for namespace in (8, 9, 10)]
            assert len({ts(row) for row in cells}) == 1
            arguments += [index, ts(cells[0])] + sum((value(row) for row in cells), [])
            trace.declared.update(key(row) for row in cells)
        trace.run("declare_journal_" + str(len(batch)), arguments, apply=False)
        cursor = batch[-1] + 1
    trace.run("declare_journal_anchor", [trace.runid, cursor, 100, LAST], apply=False)
    assert trace.fresh - trace.created17 <= trace.declared


def recipe(operation, pattern):
    slots = [7] if pattern == "single" else ([7] * 8 if pattern == "repeat8" else list(range(7, 15)))
    code = bytearray()
    actions = []
    writes = []
    for index, slot in enumerate(slots):
        if operation == "sstore":
            proposed = 9 if index % 2 == 0 or pattern != "repeat8" else 11
            code += bytes([0x60, proposed, 0x60, slot, 0x55])
            actions += ["push", "push", "store"]
            writes.append((slot, proposed))
        else:
            code += bytes([0x60, slot, 0x54])
            actions += ["push", "load"]
            if index + 1 < len(slots):
                code.append(0x50)
                actions.append("pop")
    if operation == "sstore":
        code += bytes([0x60, slots[-1], 0x54])
        actions += ["push", "load"]
    code += bytes.fromhex("60005260206000f3")
    actions += ["push", "store_output", "push", "push", "return_output"]
    cold_count = len(set(slots))
    if operation == "sload":
        gas = 2100 * cold_count + 100 * (len(slots) - cold_count)
        gas += 3 * (len(slots) + 3) + 2 * (len(slots) - 1) + 6
        answer = 5
    else:
        gas = 5000 * cold_count + 100 * (len(slots) - cold_count) + 100
        gas += 3 * (2 * len(slots) + 4) + 6
        answer = writes[-1][1]
    return bytes(code), actions, sorted(set(slots)), writes, gas, answer


def proof_nodes(trie, keys):
    return {keccak(rlp.encode(node)): rlp.encode(node) for raw in keys for node in trie.get_proof(raw)}


def compact_path(encoded):
    nibbles = [nibble for byte in encoded for nibble in (byte >> 4, byte & 15)]
    marker = nibbles[0]
    return bool(marker & 2), nibbles[1 if marker & 1 else 2:]


def tree_statistics(database, root_hash):
    kinds = collections.Counter()
    branch_depths = collections.Counter()
    leaf_entry_depths = collections.Counter()
    def visit(reference, depth):
        if reference == b"":
            return
        node = reference if isinstance(reference, list) else rlp.decode(database[reference])
        if len(node) == 17:
            kinds["branch"] += 1
            branch_depths[depth] += 1
            for child in node[:16]:
                visit(child, depth + 1)
        else:
            leaf, path = compact_path(node[0])
            kinds["leaf" if leaf else "extension"] += 1
            if leaf:
                assert depth + len(path) == 64
                leaf_entry_depths[depth] += 1
            else:
                visit(node[1], depth + len(path))
    visit(root_hash, 0)
    return dict(nodes=dict(kinds), branch_depth_histogram=dict(sorted(branch_depths.items())),
                leaf_entry_depth_histogram=dict(sorted(leaf_entry_depths.items())))


def selected_path(trie, slot):
    depth = 0
    nodes = []
    for node in trie.get_proof(keccak(slot.to_bytes(32, "big"))):
        if len(node) == 17:
            nodes.append(dict(kind="branch", depth=depth, encoded_bytes=len(rlp.encode(node))))
            depth += 1
        else:
            leaf, path = compact_path(node[0])
            nodes.append(dict(kind="leaf" if leaf else "extension", depth=depth,
                              path_length=len(path), encoded_bytes=len(rlp.encode(node))))
            depth += len(path)
    assert depth == 64
    return dict(slot=slot, nodes=nodes)


def actual_traversal_diagnostics(trace, accounts):
    work = [packet for side in trace.traversal_messages.values() for packet in side
            if packet[0] == 81 and len(packet) == 37]
    records = []
    for view in accounts["views"]:
        summary = view["summary"]
        view_id = summary[3]
        associations = set()
        for packet in work:
            old, new = packet[21:29], packet[29:37]
            sides = []
            if old[0] in (3, 4, 5) and old[1] == view_id:
                sides.append("old")
            if new[0] in (3, 4, 5) and new[1] == view_id:
                sides.append("new")
            if sides:
                associations.add((packet[2], tuple(packet[3:6]), packet[7],
                                  "shared" if len(sides) == 2 else sides[0], packet[12]))
        records.append(dict(view_id=view_id, node_kind=summary[7], encoded_bytes=summary[4],
                            source_kind=summary[6], decoded=view["decoded"],
                            associations=[dict(role=role, owner=list(owner), depth=depth, side=side,
                                               selected_count=count) for role, owner, depth, side, count in sorted(associations)],
                            first_typed_depth=min((row[2] for row in associations), default=None),
                            reason="selected_path" if any(row[4] > 0 for row in associations) else "unjoined_or_lookahead"))
    grouped = {}
    for role, label in [(1, "account"), (0, "storage")]:
        views = [record for record in records if any(item["role"] == role for item in record["associations"])]
        hashed = [record for record in views if record["source_kind"] == 0]
        grouped[label] = dict(actual_parser_views=len(views), kinds=dict(collections.Counter(record["node_kind"] for record in views)),
                              hashed_views=len(hashed), hashed_node_bytes=sum(record["encoded_bytes"] for record in hashed),
                              node_hash_keccak_permutations=sum(record["encoded_bytes"] // 136 + 1 for record in hashed))
    assert all(record["associations"] for record in records), "unjoined actual parser view"
    return dict(groups=grouped, views=records, actual_component_visits=trace.traversal_visits)


def make_case(server, output, logical_keys, operation, pattern, index):
    label = f"storage_{logical_keys}_{operation}_{pattern}"
    run = 7000 + index
    generation = 700 + index
    frame = run + 10000
    code_handle = frame + 1
    code, actions, selected, writes, charged_gas, answer = recipe(operation, pattern)
    db = {}
    storage = HexaryTrie(db)
    for slot in range(logical_keys):
        storage[keccak(slot.to_bytes(32, "big"))] = rlp.encode(5)
    old_storage = storage.root_hash
    storage_nodes = proof_nodes(storage, [keccak(slot.to_bytes(32, "big")) for slot in selected])
    world = HexaryTrie(db)
    world[keccak(CALLER.to_bytes(20, "big"))] = rlp.encode([1, 1000, EMPTY_STORAGE, EMPTY_CODE])
    world[keccak(TARGET.to_bytes(20, "big"))] = rlp.encode([1, 100, old_storage, keccak(code)])
    old_root = world.root_hash
    nodes = proof_nodes(world, [keccak(TARGET.to_bytes(20, "big"))])
    for slot, proposed in writes:
        storage[keccak(slot.to_bytes(32, "big"))] = rlp.encode(proposed)
    new_storage = storage.root_hash
    storage_nodes.update(proof_nodes(storage, [keccak(slot.to_bytes(32, "big")) for slot in selected]))
    world[keccak(TARGET.to_bytes(20, "big"))] = rlp.encode([1, 100, new_storage, keccak(code)])
    new_root = world.root_hash
    nodes.update(proof_nodes(world, [keccak(TARGET.to_bytes(20, "big"))]))
    nodes.update(storage_nodes)
    admission = dict(run=run, generation=generation, initial_clock=10, kind="call", caller=limbs(CALLER)[:3], target=limbs(TARGET)[:3], value=[0] * 4, gas=GAS,
                     input=dict(owner=run + 20000, offset=0, bytes=[]), environment=dict(gas_price=limbs(1), coinbase=limbs(12)[:3], timestamp=limbs(123), block_number=limbs(2), previous_randao=limbs(44), gas_limit=limbs(30000000), chain_id=limbs(1), base_fee=limbs(7), blob_base_fee=limbs(8), block_hashes=[], blob_hashes=[]),
                     warm_accounts=[limbs(address)[:3] for address in list(range(1, 18)) + [256, CALLER, TARGET]], warm_slots=[])
    expected_output = answer.to_bytes(32, "big")
    expected = dict(summary=dict(status=0, unused_gas=GAS - charged_gas, refund_bits=0, output_size=32, output_hash=digest(expected_output), log_count=0), events=[])
    trace = StorageTrace(server, label, run, generation)
    prefix = trace.begin(0, CALLER, TARGET, 0, b"", 0, GAS, [code])
    assert trace.owner == frame + 2
    trace.seed(kv(16, TARGET, generation, 2, 0, [1, code_handle, len(code), 1]))
    trace.seed(kv(14, TARGET, generation, 0, 0, [1, 0, 0, 0]))
    for slot in selected:
        trace.seed(kv(11, TARGET, generation, slot, 0, limbs(5)))
        trace.seed(kv(15, TARGET, generation, slot, 0, limbs(5)))
        trace.seed(kv(13, TARGET, generation, slot, 0, [0] * 4))
    metadata = trace.kval(16, TARGET, 2)
    balance = trace.kval(16, TARGET, 0)
    warm = trace.kval(14, TARGET, 0)
    prefix = flag(trace.run("root_call_resolve", prefix[1:] + value(metadata) + value(balance) + [0] * 4 + [ts(metadata), ts(balance), 0, ts(warm)]), 91)
    prefix = flag(trace.run("root_call_zero_plain", prefix[1:]), 91)
    control = flag(trace.frame_launch(prefix), 2)
    for action in actions:
        control = getattr(trace, action)(control)
    halt = control
    assert halt[4] == 0 and halt[5] == GAS - charged_gas, (label, charged_gas, halt)
    settled = trace.settle(flag(trace.run("root_halt_adapter", halt[1:]), 71))
    assert settled[4:6] == [0, GAS - charged_gas]
    actual_output = number(trace.memory(0, frame, 0)).to_bytes(32, "big")
    assert actual_output == expected_output
    count = next(record for record in trace.current.values() if len(record) == 15 and record[1] == 17)
    public_job = dict(settled=dict(zip(["run", "frame", "clock", "status", "unused_gas", "output_namespace", "output_owner", "output_offset", "output_size", "refund_bits"], settled[1:])), log_count=dict(timestamp=ts(count), count=number(count)), metadata=[], memory=[trace.asword(record) for record in trace.current.values() if len(record) == 9 and record[1] == 0], expected=expected)
    public = api(trace, "public", public_job, "public")
    for record in public["final_memory"] + public["final_metadata"]:
        row = mem(record["namespace"], record["owner"], record["index"], record["timestamp"], record["value"])
        trace.current[key(row)] = row
    metadata = trace.kval(16, TARGET, 2)
    slots = []
    for slot in selected:
        current = trace.kval(11, TARGET, slot)
        original = trace.kval(15, TARGET, slot)
        slots.append(dict(slot=limbs(slot), current_value=value(current), original_value=value(original), current_timestamp=ts(current), original_timestamp=ts(original)))
    account_job = dict(run=run, scope_owner=[0, 0, 0], generation=generation, next_owner=trace.owner, old_root=digest_word(old_root), new_root=digest_word(new_root), nodes=[dict(digest=digest_word(node_hash), bytes=list(encoded)) for node_hash, encoded in sorted(nodes.items())],
                       accounts=[dict(address=limbs(TARGET)[:3], fields=dict(metadata=dict(timestamp=ts(metadata), value=value(metadata))), lifecycle=[dict(timestamp=0, value=0) for _ in range(4)], initial_code=dict(handle=code_handle, size=len(code)), slots=slots)], manifests=[dict(handle=code_handle, size=len(code), timestamp=0, digest=digest(code))])
    accounts = api(trace, "accounts", account_job, "accounts")
    loader = next(step for step in trace.history if step["name"] == "code_load_hash_complete")
    revised = loader["args"][:]
    revised[-1] = accounts["manifest_after"][0]["timestamp"]
    trace.run("code_load_hash_complete", revised, loader["tag"].split(trace.label + ":", 1)[1], apply=False)
    claim_packet = [100, run, generation] + digest_word(old_root) + digest_word(new_root)
    trace.run("root_state_selected", claim_packet[1:] + accounts["work"][12:21], apply=False)
    auxiliary_job = dict(admission=admission, state=[dict(namespace=record[1], owner=record[2:5], key=record[6:10], timestamp=ts(record), value=value(record)) for record in trace.current.values() if len(record) == 15 and record[1] in (12, 13, 14)], input_timestamps=[], history_timestamps=[], environment_timestamps=[0] * 11)
    api(trace, "auxiliary", auxiliary_job, "auxiliary")
    close_declarations(trace)
    claim = dict(admission=admission, old_root=digest_word(old_root), new_root=digest_word(new_root), initial_next_owner=frame, final_next_owner=accounts["allocator_after"][1], expected=expected)
    steps = []
    kinds = {"accounts": "trie_accounts", "public": "root_public", "auxiliary": "root_auxiliary", "hash": "hash", "copy": "copy", "scratch": "scratch_declarations"}
    for step in trace.history:
        if "args" in step:
            operation_step = dict(kind="kernel", component=step["name"], inputs=step["args"])
        else:
            operation_step = dict(kind=kinds[step["name"]], job=step["job"])
        steps.append(dict(replacement_key=step.get("tag"), operation=operation_step))
    plan_path = output / (label + ".plan.json")
    claim_path = output / (label + ".claim.json")
    witness_path = output / (label + ".witness.json")
    plan_path.write_text(json.dumps(dict(claim=claim, steps=steps), indent=2) + "\n")
    claim_path.write_text(json.dumps(claim, indent=2) + "\n")
    result = trace.rpc(op="plan", path=str(plan_path), witness_path=str(witness_path))
    assert "error" not in result, (label, result)
    traversal = actual_traversal_diagnostics(trace, accounts)
    node_permutations = sum(group["node_hash_keccak_permutations"] for group in traversal["groups"].values())
    assert node_permutations + len(selected) + 1 == trace.traversal_visits["keccak_f"]
    assert 0 < len(code) < 136 and len(expected_output) == 32
    assert node_permutations + len(selected) + 3 == result["keccak_permutations"]
    (output / (label + ".traversal-messages.json")).write_text(json.dumps(trace.traversal_messages) + "\n")
    metadata_report = dict(logical_storage_keys=logical_keys, operation=operation, pattern=pattern, selected_slots=selected, writes=writes, gas_charged=charged_gas, gas_remaining=GAS - charged_gas, code_hex=code.hex(), code_hash=keccak(code).hex(), old_storage_root=old_storage.hex(), new_storage_root=new_storage.hex(), old_root=old_root.hex(), new_root=new_root.hex(), supplied_preimages=len(nodes), actual_traversal=traversal,
                           old_logical_tree=tree_statistics(db, old_storage), new_logical_tree=tree_statistics(db, new_storage),
                           old_selected_paths=[selected_path(HexaryTrie(db, root_hash=old_storage), slot) for slot in selected],
                           new_selected_paths=[selected_path(storage, slot) for slot in selected], journal_head=trace.head, report=result)
    (output / (label + ".metadata.json")).write_text(json.dumps(metadata_report, indent=2) + "\n")
    print("VALIDATED", label, "gas", charged_gas, "visits", result["total_visits"], "F", result["keccak_permutations"], flush=True)
    return dict(label=label, witness=str(witness_path), claim=str(claim_path), metadata=metadata_report)


def digest_word(raw_digest):
    return limbs(int.from_bytes(raw_digest, "big"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--runner", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--sizes", nargs="+", type=int, default=[32, 4096])
    parser.add_argument("--cases", nargs="+", default=[f"{operation}-{pattern}" for operation in ["sload", "sstore"] for pattern in ["single", "repeat8", "distinct8"]])
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    cases = []
    with subprocess.Popen([str(args.runner), str(args.source)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1) as server:
        ready = json.loads(server.stdout.readline())
        assert ready == dict(ready=True, components=985), ready
        for size in args.sizes:
            for name in args.cases:
                operation, pattern = name.split("-", 1)
                cases.append(make_case(server, args.output, size, operation, pattern, len(cases)))
        server.stdin.close()
    (args.output / "manifest.json").write_text(json.dumps(dict(source_components=985, program_id=PROGRAM_ID, cases=cases), indent=2) + "\n")


if __name__ == "__main__":
    main()
