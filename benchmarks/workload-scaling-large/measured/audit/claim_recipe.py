"""Pure packet/count and conditional header recipe copied from the independent audit.
No key, compiler, witness executor, prover, verifier or proof parser is invoked.
The header replay is conditional on its inferred local view partition.
"""
from collections import defaultdict
MASK = (1 << 64) - 1
M = 52
MARKER = 0x45564D4D53475031

def word(value):
    return sum(x << (64 * i) for i, x in enumerate(value))

def limbs(value):
    return [(value >> (64 * i)) & MASK for i in range(4)]

def boundaries(claim):
    """Independent literal packet construction; no saved boundary is an input."""
    a = claim['admission']
    run, gen = a['run'], a['generation']
    inp, e = a['input'], a['environment']
    size = len(inp['bytes'])
    auth = [89, run, gen, a['initial_clock'], {'call': 0, 'create': 1}[a['kind']]]
    auth += a['caller'] + a['target'] + a['value']
    auth += [a['gas'], inp['owner'], inp['offset'], size]
    env = [90, run]
    values = [a['caller'] + [0], e['gas_price'], e['coinbase'] + [0],
              e['timestamp'], e['block_number'], e['previous_randao'],
              e['gas_limit'], e['chain_id'], e['base_fee'], e['blob_base_fee'],
              [len(e['blob_hashes']), 0, 0, 0]]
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
    final = [[95, run, s['status'], s['unused_gas'], s['refund_bits'], s['output_size']]
             + s['output_hash'] + [s['log_count']]]
    for event in claim['expected']['events']:
        final.append([96, run, event['index']] + event['address'] + [event['topic_count']]
                     + [v for topic in event['topics'] for v in topic]
                     + [event['data_length']] + event['data_hash'])
    final.append([27, claim['final_next_owner']])
    return initial, final

SCHEMAS = [
    (0, 2, {0: 27}), (0, 19, {0: 89}), (0, 46, {0: 90}),
    (0, 11, {0: 100}), (0, 5, {0: 101, 1: 0}),
    (0, 12, {0: 101, 1: 1, 2: 14, 8: 0, 9: 0, 10: 0, 11: 0}),
    (0, 12, {0: 101, 1: 1, 2: 13}), (0, 9, {0: 101, 1: 2}),
    (0, 12, {0: 101, 1: 3}), (1, 2, {0: 27}),
    (1, 11, {0: 95}), (1, 28, {0: 96}),
]

def statement_and_frames(claim, frames):
    n = len(frames)
    counts = [len(v) for v in frames] + [1] + [0] * len(SCHEMAS)
    extended = frames + [[[0]]] + [[] for _ in SCHEMAS]
    ro = []
    initial, final = boundaries(claim)
    for direction, rows in enumerate((initial, final)):
        for t in rows:
            matches = [i for i, (d, width, fixed) in enumerate(SCHEMAS)
                       if direction == d and len(t) == width
                       and all(t[k] == v for k, v in fixed.items())]
            assert len(matches) == 1
            schema = matches[0]
            fixed = SCHEMAS[schema][2]
            counts[n + 1 + schema] += 1
            address = len(ro)
            extended[n + 1 + schema].append([address] + [v for k, v in enumerate(t) if k not in fixed])
            padded = t + [0] * (M - len(t))
            ro.append([direction] + padded[:6] + [MARKER] + padded[6:])
    statement = dict(counts=counts, public_input=[], initial_ram=[], final_ram=[],
                     read_once=ro, log_inv_rate=1)
    return statement, extended, initial, final

def intervals(start, end):
    while start < end:
        trailing = 64 if start == 0 else (start & -start).bit_length() - 1
        b = min((end - start).bit_length() - 1, trailing)
        yield start, b
        start += 1 << b

def ceil_log(n):
    return (n - 1).bit_length() if n else 0

def merged(ranges):
    out = []
    for lo, hi in sorted(set(ranges)):
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out

def reconstruct_header(header, frames):
    """Count/width-derived pack replay, conditional on inferred view partition.

    No compiled shape is loaded. The Boolean/native split is inferred from the
    saved header's local extent, checked against every frame width and shared
    consistently across all cases. This limitation is explicit in the report.
    """
    groups = defaultdict(list)
    for t in header['tiles']:
        groups[t['component']].append(t)
    assert set(groups) == {i for i, v in enumerate(frames) if v}
    partitions, native_ids, tiles = {}, [], []
    for c, rows in enumerate(frames):
        if not rows:
            continue
        W = len(rows[0])
        assert all(len(row) == W for row in rows)
        local = merged([(t['local']['offset'], t['local']['offset'] + (1 << t['local']['free_bits']))
                        for t in groups[c]])
        if W == 50 and local == [[0, 1600], [2048, 3648], [4096, 5696]]:
            native_ids.append(c)
            partitions[c] = 'keccak'
            ranges = [(4096, 1600, 6), (2048, 1600, 6), (0, 1600, 6)]
        else:
            assert len(local) == 1 and local[0][0] == 0
            delta = local[0][1] - W
            assert delta >= 0 and delta % 63 == 0
            p = delta // 63
            assert 0 <= p <= W
            partitions[c] = p
            ranges = [(0, 64 * p, 6), (64 * p, W - p, 0)]
        blocks = [b for b in reversed(range(len(rows).bit_length())) if len(rows) >> b & 1]
        for start, length, shift in ranges:
            first = len(tiles)
            for b in blocks:
                for x, a in intervals(start >> shift, (start + length) >> shift):
                    tiles.append(dict(component=c, instance_bits=b,
                                      local=dict(offset=x << shift, free_bits=a + shift),
                                      source_offset=0))
            tiles[first:] = sorted(tiles[first:], key=lambda t: (t['local']['offset'], -t['instance_bits']))
    def word_log(t):
        p = partitions[t['component']]
        bit = p == 'keccak' or t['local']['offset'] < 64 * p
        return t['local']['free_bits'] + t['instance_bits'] - 6 * bit
    tiles.sort(key=lambda t: -word_log(t))
    total = 0
    for t in tiles:
        t['source_offset'] = total << 6
        total += 1 << word_log(t)
    expected = dict(word_bits=ceil_log(total),
                    instance_bits=max(ceil_log(len(v)) for v in frames),
                    tiles=tiles, final_times=[])
    assert expected == header
    return total, partitions, native_ids

class FrameGeometry:
    """Only a width, not witness values; used solely for header replay."""
    def __init__(self, width):
        self.width = width

    def __len__(self):
        return self.width

class RowsGeometry:
    def __init__(self, count, width):
        self.count = count
        self.frame = FrameGeometry(width)

    def __len__(self):
        return self.count

    def __getitem__(self, index):
        assert index == 0 and self.count > 0
        return self.frame

    def __iter__(self):
        from itertools import repeat
        return repeat(self.frame, self.count)
