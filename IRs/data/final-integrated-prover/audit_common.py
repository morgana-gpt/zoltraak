"""Pure literal-claim packet helpers; no proof/key/oracle calls or module I/O."""
from pathlib import Path
from collections import Counter, defaultdict
import csv
import hashlib
import json
import math
MARKER = 4996265831119147057
M = 52
MASK = (1 << 64) - 1

def load(path):
    return json.loads(Path(path).read_text())

def file_record(path):
    path = Path(path)
    with path.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    return dict(path=str(path), bytes=path.stat().st_size, sha256=digest)

def word(value):
    return sum((x << 64 * i for i, x in enumerate(value)))

def limbs(value):
    return [value >> 64 * i & MASK for i in range(4)]

def boundaries(claim):
    """Independent literal packet construction; no saved boundary is an input."""
    a = claim['admission']
    run, gen = (a['run'], a['generation'])
    inp, e = (a['input'], a['environment'])
    size = len(inp['bytes'])
    auth = [89, run, gen, a['initial_clock'], {'call': 0, 'create': 1}[a['kind']]]
    auth += a['caller'] + a['target'] + a['value']
    auth += [a['gas'], inp['owner'], inp['offset'], size]
    env = [90, run]
    values = [a['caller'] + [0], e['gas_price'], e['coinbase'] + [0], e['timestamp'], e['block_number'], e['previous_randao'], e['gas_limit'], e['chain_id'], e['base_fee'], e['blob_base_fee'], [len(e['blob_hashes']), 0, 0, 0]]
    for v in values:
        env += v
    aux = [[101, 0, ns, run, gen] for ns in (12, 13, 14)]
    owners = a['warm_accounts']
    assert len({tuple(v) for v in owners}) == len(owners)
    for owner in sorted(owners, key=lambda v: tuple(reversed(v))):
        aux.append([101, 1, 14, run, gen] + owner + [0] * 4)
    slots = a['warm_slots']
    assert len({tuple(v['owner'] + v['slot']) for v in slots}) == len(slots)
    for item in sorted(slots, key=lambda v: tuple(reversed(v['owner'])) + tuple(reversed(v['slot']))):
        aux.append([101, 1, 13, run, gen] + item['owner'] + item['slot'])
    position = 0
    while position < size:
        address = inp['offset'] + position
        offset = address % 32
        n = min(32 - offset, size - position)
        data = bytearray(32)
        data[offset:offset + n] = bytes(inp['bytes'][position:position + n])
        aux.append([101, 2, run, inp['owner'], address // 32] + limbs(int.from_bytes(data, 'big')))
        position += n
    block_number = word(e['block_number'])
    hashes = {word(v['number']): v['hash'] for v in e['block_hashes']}
    assert len(hashes) == len(e['block_hashes'])
    for distance in range(1, min(block_number, 256) + 1):
        number = block_number - distance
        aux.append([101, 3, 18, run] + limbs(number) + hashes.get(number, [0] * 4))
    for i, value in enumerate(e['blob_hashes']):
        aux.append([101, 3, 19, run, i, 0, 0, 0] + value)
    initial = [auth, env] + aux
    initial.append([100, run, gen] + claim['old_root'] + claim['new_root'])
    initial.append([27, claim['initial_next_owner']])
    s = claim['expected']['summary']
    final = [[95, run, s['status'], s['unused_gas'], s['refund_bits'], s['output_size']] + s['output_hash'] + [s['log_count']]]
    for event in claim['expected']['events']:
        final.append([96, run, event['index']] + event['address'] + [event['topic_count']] + [v for topic in event['topics'] for v in topic] + [event['data_length']] + event['data_hash'])
    final.append([27, claim['final_next_owner']])
    return (initial, final)
SCHEMAS = [(0, 2, {0: 27}), (0, 19, {0: 89}), (0, 46, {0: 90}), (0, 11, {0: 100}), (0, 5, {0: 101, 1: 0}), (0, 12, {0: 101, 1: 1, 2: 14, 8: 0, 9: 0, 10: 0, 11: 0}), (0, 12, {0: 101, 1: 1, 2: 13}), (0, 9, {0: 101, 1: 2}), (0, 12, {0: 101, 1: 3}), (1, 2, {0: 27}), (1, 11, {0: 95}), (1, 28, {0: 96})]

def statement_and_frames(claim, frames):
    n = len(frames)
    counts = [len(v) for v in frames] + [1] + [0] * len(SCHEMAS)
    extended = frames + [[[0]]] + [[] for _ in SCHEMAS]
    ro = []
    initial, final = boundaries(claim)
    for direction, rows in enumerate((initial, final)):
        for t in rows:
            matches = [i for i, (d, width, fixed) in enumerate(SCHEMAS) if direction == d and len(t) == width and all((t[k] == v for k, v in fixed.items()))]
            assert len(matches) == 1
            schema = matches[0]
            fixed = SCHEMAS[schema][2]
            counts[n + 1 + schema] += 1
            address = len(ro)
            extended[n + 1 + schema].append([address] + [v for k, v in enumerate(t) if k not in fixed])
            padded = t + [0] * (M - len(t))
            ro.append([direction] + padded[:6] + [MARKER] + padded[6:])
    statement = dict(counts=counts, public_input=[], initial_ram=[], final_ram=[], read_once=ro, log_inv_rate=1)
    return (statement, extended, initial, final)
import statistics, subprocess
