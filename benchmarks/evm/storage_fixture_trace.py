"""Explicit resource-history advice for the storage benchmark recipes.

This is a fixture builder, not an EVM interpreter. Actual component matrices,
native hashes and the maintained MessagePlan validator decide acceptance.
"""
import collections, json, subprocess, copy
from pathlib import Path
from eth_hash.auto import keccak
import rlp
M = (1 << 64) - 1
LAST = 1000000

def limbs(x):
    return [x >> 64 * i & M for i in range(4)]

def word(b):
    return limbs(int.from_bytes(b.ljust(32, b'\x00'), 'big'))

def digest(b):
    return word(keccak(b))

def mem(ns, o, k, t, v):
    return [1, ns, o, k, t, *v]

def kv(ns, o, g, k, t, v):
    return [1, ns, *limbs(o)[:3], g, k, 0, 0, 0, t, *v]

def key(r):
    return tuple(r[:4] if len(r) == 9 else r[:10])

def ts(r):
    return r[4 if len(r) == 9 else 10]

def value(r):
    return r[5 if len(r) == 9 else 11:]

def flag(r, f):
    return next((x for x in r['sends'] if x[0] == f))

class Trace:

    def __init__(self, p, label, runid, gen=7):
        self.p = p
        self.label = label
        self.runid = runid
        self.gen = gen
        self.current = {}
        self.initial = {}
        self.fresh = set()
        self.declared = set()
        self.demands = []
        self.scans = []
        self.history = []
        self.owner = 0
        self.head = 0
        self.auth = []
        self.frames = set()
        self.created17 = set()

    def rpc(self, **c):
        self.p.stdin.write(json.dumps(c) + '\n')
        self.p.stdin.flush()
        s = self.p.stdout.readline()
        assert s, ('serverexit', self.p.poll())
        return json.loads(s)

    def seed(self, r, fresh=False):
        k = key(r)
        assert k not in self.current, (k, 'dup seed')
        self.current[k] = r[:]
        if fresh:
            self.fresh.add(k)
        else:
            self.initial[k] = r[:]

    def memory(self, ns, o, k):
        q = (1, ns, o, k)
        if q not in self.current:
            self.seed(mem(ns, o, k, 0, [0] * 4), fresh=ns in (8, 9, 10) or (ns in (0, 3, 4) and o in self.frames))
        return self.current[q][:]

    def kval(self, ns, o, k):
        r = kv(ns, o, self.gen, k, 0, [0] * 4)
        q = key(r)
        if q not in self.current:
            self.seed(r)
        return self.current[q][:]

    def apply(self, r, scanner=False):
        ins = [x for x in r['receives'] if x[0] == 1]
        outs = [x for x in r['sends'] if x[0] == 1]
        if scanner:
            for x in outs[:]:
                if len(x) == 9 and x[1] in (1, 5, 7):
                    old = next((y for y in ins if y[:4] == x[:4] and y[5:] == x[5:]))
                    ins.remove(old)
                    outs.remove(x)
                    self.seed(x, True)
                    self.declared.add(key(x))
        ci = collections.Counter(map(tuple, ins))
        co = collections.Counter(map(tuple, outs))
        a = list((ci - co).elements())
        b = list((co - ci).elements())
        assert len({key(x) for x in a}) == len(a), ('duplicateactive', a)
        for x in a:
            x = list(x)
            k = key(x)
            if k not in self.current:
                if len(x) == 9:
                    self.memory(x[1], x[2], x[3])
                else:
                    assert ts(x) == 0 and value(x) == [0] * 4, ('unknownnonzero', x)
                    self.seed(x)
            assert self.current[k] == x, ('stale', x, self.current[k])
            j = next((j for j, y in enumerate(b) if key(y) == k))
            y = list(b.pop(j))
            assert ts(y) > ts(x), (x, y)
            self.current[k] = y
        for y in b:
            y = list(y)
            assert y[1] == 17 and ts(y) == 0 and (value(y) == [0] * 4), ('unpairedout', y)
            self.seed(y, True)
            self.created17.add(key(y))
        for x in r['sends']:
            if x[0] == 27:
                self.owner = x[1]
            if x[0] == 21:
                self.head = x[2]
            if x[0] == 5:
                self.demands.append(x)

    def run(self, n, a, suffix=None, apply=True, scanner=False, store=True, valid=True):
        tag = self.label + ':' + (suffix or str(len(self.history)) + ':' + n)
        r = self.rpc(op='run', name=n, args=a, tag=tag, store=store)
        assert ('error' not in r) == valid, (n, a, r)
        if valid:
            if apply:
                self.apply(r, scanner)
            self.history.append(dict(name=n, args=a, result=r, tag=tag))
        return r

    def bulk(self, op, job, suffix):
        r = self.rpc(op=op, job=job, tag=self.label + ':' + suffix)
        assert 'error' not in r, r
        self.apply(r)
        self.history.append(dict(name=op, job=job, result=r))
        return r['report']

    def load_direct(self, request, data):
        K = self.owner
        s = self.run('code_load_direct', request[1:] + [K])
        cur = flag(s, 37)
        while cur[7]:
            i = cur[6]
            args = cur[1:9] + word(data[32 * i:32 * i + 32]) + [0, 0, 0, 0]
            name = 'code_scan_direct_' + ('first' if i == 0 else 'rest')
            tag = 'directscan' + str(K) + '_' + str(i)
            s = self.run(name, args, tag, scanner=True)
            self.scans.append((name, args, tag, K, i, i == 0))
            cur = flag(s, 37)
        s = self.run('code_scan_done', cur[1:] + [0, 0])
        req = flag(s, 32)
        saved = flag(s, 38)
        h = self.bulk('hash', dict(run=self.runid, ticket=req[2], clock=req[3], source_namespace=5, source_owner=K, source_address=0, byte_count=len(data), memory=[self.asword(self.memory(5, K, i)) for i in range((len(data) + 31) // 32)]), 'directhash' + str(K))
        assert h['request'] == req
        ready = self.run('code_load_hash_complete', saved[1:] + h['completion'][3:8] + [0])
        out = flag(ready, 40)
        assert out[6:] == digest(data)
        return out

    def asword(self, r):
        return dict(namespace=r[1], owner=r[2], index=r[3], timestamp=r[4], value=r[5:])

    def begin(self, kind, caller, target, amount, data=b'', offset=0, gas=10000, codes=()):
        frame = self.runid + 10000
        self.frames.add(frame)
        owner = self.runid + 20000
        clock = 10
        msg = [self.runid, self.gen, clock, kind, *limbs(caller)[:3], *limbs(target)[:3], *limbs(amount), gas, owner, offset, len(data)]
        self.auth = [[89] + msg, [27, frame]]
        args = msg + [frame, 1 << 20, 1024, LAST, 100, LAST, len(codes), 1 << 30]
        s = self.run('root_message_begin', args)
        p = flag(s, 91)
        cat = flag(s, 94)
        for b in codes:
            K = self.owner
            s = self.run('root_catalogue_request', cat[1:] + [K, len(b), *digest(b)])
            wait = flag(s, 94)
            ready = self.load_direct(flag(s, 36), b)
            s = self.run('root_catalogue_join', wait[1:] + [ready[3]])
            cat = flag(s, 94)
        s = self.run('root_catalogue_finish', p[1:] + [cat[4]])
        p = flag(s, 91)
        if data:
            backing = bytearray(offset % 32) + data
            start = offset // 32
            for i in range((len(backing) + 31) // 32):
                self.seed(mem(2, owner, start + i, 0, word(backing[32 * i:32 * i + 32])))
        return p

    def frame_launch(self, p):
        s = self.run('root_frame_create' if p[6] else 'root_frame_call', p[1:])
        p = flag(s, 91)
        if p[26]:
            s = self.run('root_launch_native', p[1:])
        elif p[25] == 0:
            s = self.run('root_launch_empty', p[1:])
        else:
            raw = self.memory(5, p[24], 0)
            s = self.run('root_launch_code', p[1:] + raw[5:] + [raw[4]])
        return s

    def settle(self, result):
        assert result[4] == 0, 'The storage control recipes are successful root calls.'
        refund = self.memory(4, result[2], 259)
        completion = self.run('root_settle_success', result[1:] + [refund[5], refund[4], self.head])
        return flag(completion, 88)
