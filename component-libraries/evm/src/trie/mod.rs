//! Authenticate both block roots with one synchronous call tree. The
//! controller's persistent histories terminate here, after all reverts.
use crate::{Table, Wire, boundary::close_history, channels::*, keccak::Chunk};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, U, advice, component, component_registry, helpers::*, id,
    primitives::*,
};
#[doc(hidden)]
pub mod align;
pub mod proof;
mod rlp;
pub use proof::{Account, Proof};
pub use rlp::creation_address;
use rlp::*;

component_registry!(pub TRIE: [keep,storage,account,sibling,fork,branch,forward,extension,align::slide]);

fn resize(b: &mut Builder<impl Config>, x: Wire, n: usize) -> Wire {
    if x.bits() > n {
        b.apply(split, (x, n)).0
    } else if x.bits() < n {
        b.apply(zero_ext_high, (x, n))
    } else {
        x
    }
}
fn eq(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> Wire {
    let diff = b.apply(xor, (x, y));
    is_zero(b, diff)
}

#[derive(Clone, Copy)]
struct Ref {
    bytes: Wire,
    len: Wire,
}

impl Ref {
    fn present(self, b: &mut Builder<impl Config>, present: Wire) -> Self {
        let mut mask = |x: Wire| {
            let clear = zero(b, x.bits());
            select(b, present, x, clear)
        };
        Self {
            bytes: mask(self.bytes),
            len: mask(self.len),
        }
    }
    fn root(self, b: &mut Builder<impl Config>) -> Wire {
        let empty = is_zero(b, self.len);
        let digest = num(b, 32);
        let clear = num(b, 0);
        let expected = select(b, empty, clear, digest);
        assert_equal(b, self.len, expected);
        // Keccak of the single RLP byte 0x80, in serialized order.
        let nil = b.constant(
            256,
            &[
                0xa655cc1b171fe856,
                0x6ef8c092e64583ff,
                0xc0ad6c991be0485b,
                0x21b463e3b52f6201,
            ],
        );
        select(b, empty, nil, self.bytes)
    }
}

const VISIT: [usize; 6] = [2, 160, 7, 256, 7, 7];
struct Visit {
    storage: Wire,
    owner: Wire,
    depth: Wire,
    prefix: Wire,
    start: [Wire; 2],
}

impl Visit {
    fn receive(b: &Builder<impl Config>) -> Self {
        let [storage, owner, depth, prefix, x, y] = std::array::from_fn(|i| b.wtns_input(i));
        Self {
            storage,
            owner,
            depth,
            prefix,
            start: [x, y],
        }
    }

    // All targets have the same signature. Advice can choose only a checked
    // terminal or a strictly deeper split. Both returned refs are bound.
    fn call(&self, b: &mut Builder<impl CallConvention>) -> [Ref; 2] {
        let [kind] = proof::kind::apply(b, []);
        let kind = b.to_wtns(kind);
        let [lo, mid, hi] = std::array::from_fn(|i| b.apply(broadcast, (kind, i, 1)));
        let a = select(b, lo, id!(storage), id!(keep));
        let c = select(b, lo, id!(sibling), id!(account));
        let terminal = select(b, mid, c, a);
        let inner = select(b, lo, id!(extension), id!(fork));
        let target = select(b, hi, inner, terminal);
        let [x, y] = self.start;
        let args = [self.storage, self.owner, self.depth, self.prefix, x, y];
        let [a, n, c, m] = b.call_sync(target, &args, [256, 16, 256, 16]);
        [Ref { bytes: a, len: n }, Ref { bytes: c, len: m }]
    }

    fn check(&self, b: &mut Builder<impl Config>, key: Wire) {
        let prefix = top(b, key, self.depth);
        assert_equal(b, self.prefix, prefix)
    }
}

fn roots(b: &mut Builder<impl CallConvention>, storage: Wire, owner: Wire) -> [Wire; 2] {
    let depth = zero(b, 7);
    let prefix = zero(b, 256);
    Visit {
        storage,
        owner,
        depth,
        prefix,
        start: [depth; 2],
    }
    .call(b)
    .map(|x| x.root(b))
}

/// Call exactly once at block end. Both state roots are EVM integers
/// supplied by the block statement. Seed WG1 with Proof::seed before execution.
pub fn authenticate(b: &mut Builder<impl CallConvention>, before: Wire, after: Wire) {
    let scope = zero(b, 2);
    let owner = zero(b, 160);
    for (actual, expected) in roots(b, scope, owner).into_iter().zip([before, after]) {
        let digest = b.apply(crate::bytes::swap_bytes, actual);
        assert_equal(b, digest, expected);
    }
}

fn top(b: &mut Builder<impl Config>, key: Wire, depth: Wire) -> Wire {
    let max = b.constant(7, &[64]);
    let n = checked_sub(b, max, depth);
    let bits = b.apply(zero_ext_low, (n, 9));
    shr(b, key, bits)
}
fn reply(b: &mut Builder<impl Config>, [x, y]: [Ref; 2]) {
    b.wtns_return([x.bytes, x.len, y.bytes, y.len]);
}

// Any nonempty unopened reference must already be at its physical
// position on BOTH sides. Otherwise it could conceal an absent-key query.
#[component(wtns_inputs=VISIT)]
pub fn keep(b: &mut Builder) {
    let v = Visit::receive(b);
    let [len, bytes] = proof::kept::apply(b, []).map(|x| b.to_wtns(x));
    Chunk::checked(b, bytes, len);
    let empty = is_zero(b, len);
    // An embedded child must occupy exactly one RLP list. Otherwise
    // advice could shift the positions of subsequent branch entries.
    let tag = resize(b, bytes, 8);
    let bias = b.constant(8, &[0xbf]);
    let size = resize(b, len, 8);
    let header = checked_add(b, bias, size);
    let digest = b.apply(broadcast, (len, 5, 1));
    let exempt = b.apply(xor, (digest, empty));
    let checked = select(b, exempt, tag, header);
    assert_equal(b, checked, tag);
    for start in v.start {
        let depth = select(b, empty, start, v.depth);
        assert_equal(b, depth, start);
    }
    let len = resize(b, len, 16);
    reply(b, [Ref { bytes, len }; 2]);
}

#[component(wtns_inputs=VISIT)]
pub fn fork(b: &mut Builder) {
    let v = Visit::receive(b);
    let [key, depth, x, y] = proof::fork::apply(b, [v.owner]).map(|x| b.to_wtns(x));
    v.check(b, key);
    at_most(b, v.depth, depth);
    let next = bump(b, depth);
    let limit = b.constant(7, &[64]);
    at_most(b, next, limit);
    let prefix = top(b, key, depth);
    let base = b.apply(shift_up, (prefix, 4));
    let real = [x, y];
    let start = std::array::from_fn(|i| select(b, real[i], next, v.start[i]));
    let mut args = [
        vec![prefix, depth, v.start[0]],
        vec![prefix, depth, v.start[1]],
    ];
    for i in 0..16 {
        let digit = b.constant(256, &[i, 0, 0, 0]);
        let prefix = b.apply(xor, (base, digit));
        let visit = Visit {
            depth: next,
            prefix,
            start,
            ..v
        };
        for (side, child) in visit.call(b).into_iter().enumerate() {
            args[side].extend([child.bytes, child.len]);
        }
    }
    let results = std::array::from_fn(|i| {
        let target = select(b, real[i], id!(branch), id!(forward));
        let [bytes, len] = b.call_sync(target, &args[i], [256, 16]);
        Ref { bytes, len }
    });
    reply(b, results)
}

const MERGE: [usize; 35] = {
    let mut args = [256; 35];
    args[1] = 7;
    args[2] = 7;
    let mut i = 4;
    while i < 35 {
        args[i] = 16;
        i += 2;
    }
    args
};

fn children(b: &mut Builder<impl Config>, real: bool) -> [Ref; 16] {
    let mut count = zero(b, 5);
    let children = std::array::from_fn(|i| {
        let child = Ref {
            bytes: b.wtns_input(3 + i * 2),
            len: b.wtns_input(4 + i * 2),
        };
        let empty = is_zero(b, child.len);
        let occupied = b.apply(not, empty);
        let n = resize(b, occupied, 5);
        count = checked_add(b, count, n);
        child
    });
    let two = b.constant(5, &[2]);
    let (_, few) = overflowing_sub(b, count, two);
    let expected = b.constant(1, &[(!real) as u64]);
    assert_equal(b, few, expected);
    children
}

#[component(wtns_inputs=MERGE)]
pub fn forward(b: &mut Builder) {
    // Empty refs are all zero. XOR keeps the sole surviving child.
    let out = children(b, false)
        .into_iter()
        .reduce(|x, y| Ref {
            bytes: b.apply(xor, (x.bytes, y.bytes)),
            len: b.apply(xor, (x.len, y.len)),
        })
        .unwrap();
    b.wtns_return([out.bytes, out.len]);
}

#[component(wtns_inputs=MERGE)]
pub fn branch(b: &mut Builder) {
    let [key, depth, start] = std::array::from_fn(|i| b.wtns_input(i));
    let fields = children(b, true).map(|x| child_field(b, x));
    let encoded = align::encode_branch(b, fields);
    let at_root = is_zero(b, depth);
    let branch = node_encoded(b, encoded, at_root);
    let out = wrap(b, key, depth, start, branch);
    b.wtns_return([out.bytes, out.len]);
}

// At a split exactly at the endpoint the new parent references the
// underlying branch directly. A zero-length extension is never encoded.
fn wrap(
    b: &mut Builder<impl CallConvention>,
    key: Wire,
    depth: Wire,
    start: Wire,
    branch: Ref,
) -> Ref {
    let n = checked_sub(b, depth, start);
    let direct = is_zero(b, n);
    if b.branch(direct) {
        return branch;
    }
    let path = compact(b, key, n, false);
    let child = child_field(b, branch);
    let root = is_zero(b, start);
    node(b, &[path, child], root)
}

// An original, nonempty extension authenticates both the endpoint and
// the hash of the branch there. Preserve both across a change of start.
// An arbitrary frozen hash still needs its top node if it moves.
#[component(wtns_inputs=VISIT)]
pub fn extension(b: &mut Builder) {
    let v = Visit::receive(b);
    let [path, end, digest] = proof::extension::apply(b, []).map(|x| b.to_wtns(x));
    v.check(b, path);
    for start in v.start {
        at_most(b, start, v.depth);
    }
    at_most(b, v.depth, end);
    let limit = b.constant(7, &[64]);
    before(b, end, limit);
    before(b, v.start[0], end);
    let key = top(b, path, end);
    let child = Ref {
        bytes: digest,
        len: num(b, 32),
    };
    let sides = v.start.map(|start| wrap(b, key, end, start, child));
    reply(b, sides)
}

fn leaf(b: &mut Builder<impl CallConvention>, path: Wire, start: Wire, payload: Bytes) -> Ref {
    let depth = b.constant(7, &[64]);
    let remaining = checked_sub(b, depth, start);
    let key = compact(b, path, remaining, true);
    let value = encode(b, payload, false);
    let root = is_zero(b, start);
    node(b, &[key, value], root)
}

#[component(wtns_inputs=VISIT)]
pub fn sibling(b: &mut Builder) {
    let v = Visit::receive(b);
    let [key, value, n] = proof::sibling::apply(b, []).map(|x| b.to_wtns(x));
    v.check(b, key);
    let limit = b.constant(8, &[128]);
    let nil = zero(b, 8);
    before(b, nil, n);
    at_most(b, n, limit);
    let bits = b.apply(zero_ext_low, (n, 11));
    let unused = shr(b, value, bits);
    let clear = zero(b, 1024);
    assert_equal(b, unused, clear);
    let data = Bytes(value, resize(b, n, 16));
    let sides = v.start.map(|start| leaf(b, key, start, data));
    reply(b, sides)
}

// Only the authenticated terminal emits time zero. The clocked reads,
// writes and rollback rows must form a single chain ending at close_slot.
fn history(
    b: &mut Builder<impl Config>,
    domain: Wire,
    owner: Wire,
    index: Wire,
    old: Wire,
) -> Wire {
    let time = zero(b, 64);
    Channel::Slot.send(b, &[domain, owner, index, time, old]);
    close_history(b, domain, owner, index)
}

#[component(wtns_inputs=VISIT)]
pub fn storage(b: &mut Builder) {
    let v = Visit::receive(b);
    let (old_side, fresh) = b.apply(split, (v.storage, 1));
    let one = b.apply(xor, (old_side, fresh));
    require(b, one);
    let [slot, old] = proof::slot::apply(b, []).map(|x| b.to_wtns(x));
    let path = secure_key(b, slot);
    v.check(b, path);
    let domain = crate::storage::storage_domain(b, fresh);
    let new = history(b, domain, v.owner, slot, old);
    let refs = std::array::from_fn(|i| {
        let word = [old, new][i];
        let empty = is_zero(b, word);
        let present = b.apply(not, empty);
        let scalar = integer(b, word);
        leaf(b, path, v.start[i], scalar).present(b, present)
    });
    reply(b, refs);
}

#[component(wtns_inputs=VISIT)]
pub fn account(b: &mut Builder) {
    let v = Visit::receive(b);
    let accounts = zero(b, 2);
    assert_equal(b, v.storage, accounts);
    let [addr, exists, nonce, balance, code] = proof::account::apply(b, []).map(|x| b.to_wtns(x));
    let path = secure_key(b, addr);
    v.check(b, path);
    let old = [exists, nonce, balance, code];
    let domain = Table::Account.persistent_domain(b);
    let new = std::array::from_fn(|i| {
        let field = b.constant(256, &[i as u64, 0, 0, 0]);
        history(b, domain, addr, field, old[i])
    });
    // Keep the old and fresh tries disjoint. An opaque original root can
    // remain unopened even if the entire namespace is discarded.
    let field = b.constant(256, &[4, 0, 0, 0]);
    let clear = zero(b, 256);
    let marker = history(b, domain, addr, field, clear);
    let marker = checked_narrow(b, marker, 24);
    let unchanged = is_zero(b, marker);
    let storage = b.constant(2, &[1]);
    let [initial, updated] = roots(b, storage, addr);
    let replacement = b.constant(2, &[2]);
    let [empty, fresh] = roots(b, replacement, addr);
    let nil = Ref {
        bytes: clear,
        len: num(b, 0),
    }
    .root(b);
    assert_equal(b, empty, nil);
    let inactive = select(b, unchanged, fresh, nil);
    assert_equal(b, inactive, nil);
    let hashes = [initial, select(b, unchanged, updated, fresh)];
    let refs = std::array::from_fn(|i| {
        let [exists, nonce, balance, code] = [old, new][i];
        let present = resize(b, exists, 1);
        let canonical = resize(b, present, 256);
        assert_equal(b, exists, canonical);
        let high = b.apply(split, (nonce, 64)).1;
        let clear = zero(b, 192);
        assert_equal(b, high, clear);
        let none = zero(b, 256);
        let empty = Ref {
            bytes: none,
            len: num(b, 0),
        }
        .root(b);
        for (value, default) in [
            (nonce, none),
            (balance, none),
            (code, none),
            (hashes[i], empty),
        ] {
            let checked = select(b, present, value, default);
            assert_equal(b, checked, value);
        }
        let raw = b.apply(crate::bytes::swap_bytes, code);
        let fields = [
            integer(b, nonce),
            integer(b, balance),
            digest_field(b, hashes[i]),
            digest_field(b, raw),
        ];
        let body = concat(b, &fields);
        let payload = encode(b, body, true);
        leaf(b, path, v.start[i], payload).present(b, present)
    });
    reply(b, refs)
}

// Block inputs and ordered body lists live outside the state component registry.
pub mod ordered;
pub(crate) mod raw;

// Lengths, status and chain IDs have at most eight bytes before RLP encoding.
pub(crate) fn index_chunk(b: &mut Builder<impl Config>, x: Wire) -> Chunk {
    assert!(x.bits() <= 64);
    let Bytes(word, len) = integer(b, x);
    Chunk {
        word: resize(b, word, 256),
        len: resize(b, len, 6),
    }
}

// WG1 has already opened the histories on demand. Seed only the walk,
// leaving the final cell values and timestamps intact.
#[doc(hidden)]
#[advice(ordered)]
pub fn prepare_state<S: crate::EvmState>(s: &mut S) {
    let state = s.evm();
    if let Some(raw) = state.prestate.take() {
        assert!(
            state.trie.is_empty(),
            "cannot mix raw and structured inputs"
        );
        let proof = raw.finish(state);
        if matches!(proof, Proof::Split { .. }) {
            state.trie_walk = proof::Walk::Prepared;
        }
        state.trie.push(proof);
    }
}

/// Compute the same pair checked by authenticate for the block's final row.
pub fn state_roots(b: &mut Builder<impl CallConvention>) -> [Wire; 2] {
    prepare_state::apply(b, []);
    let scope = zero(b, 2);
    let owner = zero(b, 160);
    roots(b, scope, owner).map(|x| b.apply(crate::bytes::swap_bytes, x))
}
