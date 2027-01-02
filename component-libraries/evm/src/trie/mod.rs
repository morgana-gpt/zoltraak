//! Authenticate both block roots with one synchronous call tree. The
//! controller's persistent histories terminate here, after all reverts.
use crate::{Bits, Table, Wire, boundary::close_history, channels::Channel, keccak::Chunk};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, Lanes, U, advice, component, component_registry,
    helpers::*, id, primitives::*,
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

/// A child reference is either empty (all zero), an embedded RLP node
/// shorter than 32 bytes, or a 32-byte hash. A nonempty root is always hashed.
#[derive(Clone, Copy, Lanes)]
struct ChildRef {
    bytes: Bits<256>,
    len: Bits<16>,
}

impl ChildRef {
    fn empty(b: &mut Builder<impl Config>) -> Self {
        Self {
            bytes: b.literal(0),
            len: b.literal(0),
        }
    }

    fn present(self, b: &mut Builder<impl Config>, present: Bits<1>) -> Self {
        let empty = Self::empty(b);
        Self {
            bytes: present.select(b, self.bytes, empty.bytes),
            len: present.select(b, self.len, empty.len),
        }
    }

    fn root(self, b: &mut Builder<impl Config>) -> Bits<256> {
        let empty = self.len.is_zero(b);
        let digest = b.literal(32);
        let clear = b.literal(0);
        let expected = empty.select(b, clear, digest);
        self.len.assert_equal(b, expected);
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
        empty.select(b, b.typed(nil), self.bytes)
    }
}

/// Visit the same prefix before and after execution. Each side may start
/// its compact path at a different depth. All depths count nibbles.
#[derive(Clone, Copy, Lanes)]
struct Visit {
    scope: Bits<2>,
    owner: Bits<160>,
    depth: Bits<7>,
    prefix: Bits<256>,
    start: [Bits<7>; 2],
}

impl Visit {
    // All targets have the same signature. Advice can choose only a checked
    // terminal or a strictly deeper split. Both returned refs are bound.
    fn call(self, b: &mut Builder<impl CallConvention>) -> [ChildRef; 2] {
        let [kind] = proof::kind::apply(b, []);
        let kind = b.to_wtns(kind);
        let [lo, mid, hi] = std::array::from_fn(|i| b.apply(broadcast, (kind, i, 1)));
        let a = select(b, lo, id!(storage), id!(keep));
        let c = select(b, lo, id!(sibling), id!(account));
        let terminal = select(b, mid, c, a);
        let inner = select(b, lo, id!(extension), id!(fork));
        let target = select(b, hi, inner, terminal);
        b.call_sync_record(target, self)
    }

    fn check(&self, b: &mut Builder<impl Config>, key: Bits<256>) {
        let prefix = top(b, key, self.depth);
        self.prefix.assert_equal(b, prefix);
    }
}

fn roots(b: &mut Builder<impl CallConvention>, scope: Bits<2>, owner: Bits<160>) -> [Bits<256>; 2] {
    let depth = b.literal(0);
    Visit {
        scope,
        owner,
        depth,
        prefix: b.literal(0),
        start: [depth; 2],
    }
    .call(b)
    .map(|x| x.root(b))
}

/// Call exactly once at block end. Both state roots are EVM integers
/// supplied by the block statement. Seed WG1 with Proof::seed before execution.
pub fn authenticate(b: &mut Builder<impl CallConvention>, before: Wire, after: Wire) {
    for (actual, expected) in account_roots(b).into_iter().zip([before, after]) {
        assert_equal(b, actual, expected);
    }
}

fn account_roots(b: &mut Builder<impl CallConvention>) -> [Wire; 2] {
    let scope = b.literal(0);
    let owner = b.literal(0);
    roots(b, scope, owner).map(|x| b.apply(crate::bytes::swap_bytes, x.untyped()))
}

fn top(b: &mut Builder<impl Config>, key: Bits<256>, depth: Bits<7>) -> Bits<256> {
    let max = b.literal(64);
    let n = max.checked_sub(b, depth);
    let bits = n.pad_low::<9>(b);
    let prefix = shr(b, key.untyped(), bits.untyped());
    b.typed(prefix)
}

// Any nonempty unopened reference must already be at its physical
// position on BOTH sides. Otherwise it could conceal an absent-key query.
#[component(wtns_inputs=Visit::widths())]
pub fn keep(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let [len, bytes] = proof::kept::apply(b, []).map(|x| b.to_wtns(x));
    let chunk = Chunk::checked(b, bytes, len);
    let empty = chunk.len.is_zero(b);
    // An embedded child must occupy exactly one RLP list. Otherwise
    // advice could shift the positions of subsequent branch entries.
    let tag = chunk.word.low::<8>(b);
    let bias = b.literal::<8>(0xbf);
    let size = chunk.len.zero_extend(b);
    let header = bias.checked_add(b, size);
    let digest = b.apply(broadcast, (len, 5, 1));
    let exempt = b.typed(digest).xor(b, empty);
    let checked = exempt.select(b, tag, header);
    checked.assert_equal(b, tag);
    for start in v.start {
        let depth = empty.select(b, start, v.depth);
        depth.assert_equal(b, start);
    }
    let child = ChildRef {
        bytes: chunk.word,
        len: chunk.len.zero_extend(b),
    };
    b.wtns_return([child; 2].into_lanes());
}

/// State and ordered tries use the same radix-16 split. State keys have
/// 64 nibbles. An RLP-encoded list index has at most 10.
struct Split {
    prefix: Bits<256>,
    depth: Bits<7>,
    next: Bits<7>,
}

impl Split {
    fn checked(
        b: &mut Builder<impl Config>,
        key: Bits<256>,
        ancestor: Bits<256>,
        start: Bits<7>,
        depth: Bits<7>,
        limit: u64,
    ) -> Self {
        let expected = top(b, key, start);
        ancestor.assert_equal(b, expected);
        start.assert_le(b, depth);
        let next = depth.checked_increment(b);
        let limit = b.literal(limit);
        next.assert_le(b, limit);
        let prefix = top(b, key, depth);
        Self {
            prefix,
            depth,
            next,
        }
    }

    fn children<C: Config, T>(
        &self,
        b: &mut Builder<C>,
        mut visit: impl FnMut(&mut Builder<C>, Bits<256>) -> T,
    ) -> [T; 16] {
        let base = self.prefix.shift_up(b, 4);
        std::array::from_fn(|i| {
            let digit = b.literal(i as u64);
            let prefix = base.xor(b, digit);
            visit(b, prefix)
        })
    }

    fn merge(&self, start: Bits<7>, children: [ChildRef; 16]) -> Merge {
        Merge {
            prefix: self.prefix,
            depth: self.depth,
            start,
            children,
        }
    }
}

#[component(wtns_inputs=Visit::widths())]
pub fn fork(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let [key, depth, x, y] = proof::fork::apply(b, [v.owner.untyped()]).map(|x| b.to_wtns(x));
    let fork_point = Split::checked(b, b.typed(key), v.prefix, v.depth, b.typed(depth), 64);
    let real = [x, y].map(|x| b.typed::<1>(x));
    let start = std::array::from_fn(|i| real[i].select(b, fork_point.next, v.start[i]));
    let children = fork_point.children(b, |b, prefix| {
        Visit {
            depth: fork_point.next,
            prefix,
            start,
            ..v
        }
        .call(b)
    });
    let results: [ChildRef; 2] = std::array::from_fn(|i| {
        let target = select(b, real[i].untyped(), id!(branch), id!(forward));
        let args = fork_point.merge(v.start[i], children.map(|pair| pair[i]));
        b.call_sync_record(target, args)
    });
    b.wtns_return(results.into_lanes());
}

#[derive(Lanes)]
struct Merge {
    prefix: Bits<256>,
    depth: Bits<7>,
    start: Bits<7>,
    children: [ChildRef; 16],
}

impl Merge {
    /// The decision to encode a branch or to forward an only child is
    /// constrained independently on each side of the state transition.
    fn fewer_than_two(&self, b: &mut Builder<impl Config>) -> Bits<1> {
        let mut count = b.literal::<5>(0);
        for child in self.children {
            let occupied = child.len.is_zero(b).not(b);
            let n = occupied.zero_extend(b);
            count = count.checked_add(b, n);
        }
        let two = b.literal(2);
        count.overflowing_sub(b, two).1
    }
}

#[component(wtns_inputs=Merge::widths())]
pub fn forward(b: &mut Builder) {
    let input: Merge = b.input_lanes(0);
    input.fewer_than_two(b).require(b);
    // Empty refs are all zero. XOR keeps the sole surviving child.
    let out = input
        .children
        .into_iter()
        .reduce(|x, y| ChildRef {
            bytes: x.bytes.xor(b, y.bytes),
            len: x.len.xor(b, y.len),
        })
        .unwrap();
    b.wtns_return(out.into_lanes());
}

#[component(wtns_inputs=Merge::widths())]
pub fn branch(b: &mut Builder) {
    let input: Merge = b.input_lanes(0);
    let few = input.fewer_than_two(b);
    let no = b.literal(0);
    few.assert_equal(b, no);
    let fields = input.children.map(|x| child_field(b, x));
    let encoded = align::encode_branch(b, fields);
    let at_root = input.depth.is_zero(b);
    let branch = node_encoded(b, encoded, at_root);
    let out = wrap(b, input.prefix, input.depth, input.start, branch);
    b.wtns_return(out.into_lanes());
}

// At a split exactly at the endpoint the new parent references the
// underlying branch directly. A zero-length extension is never encoded.
fn wrap(
    b: &mut Builder<impl CallConvention>,
    key: Bits<256>,
    depth: Bits<7>,
    start: Bits<7>,
    branch: ChildRef,
) -> ChildRef {
    let n = depth.checked_sub(b, start);
    if n.is_zero(b).branch(b) {
        return branch;
    }
    let path = compact(b, key, n, false);
    let child = child_field(b, branch);
    let root = start.is_zero(b);
    node(b, &[path, child], root)
}

// An original, nonempty extension authenticates both the endpoint and
// the hash of the branch there. Preserve both across a change of start.
// An arbitrary frozen hash still needs its top node if it moves.
#[component(wtns_inputs=Visit::widths())]
pub fn extension(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let [path, end, digest] = proof::extension::apply(b, []).map(|x| b.to_wtns(x));
    let path = b.typed(path);
    let end = b.typed(end);
    v.check(b, path);
    for start in v.start {
        start.assert_le(b, v.depth);
    }
    v.depth.assert_le(b, end);
    let limit = b.literal(64);
    end.assert_lt(b, limit);
    v.start[0].assert_lt(b, end);
    let key = top(b, path, end);
    let child = ChildRef {
        bytes: b.typed(digest),
        len: b.literal(32),
    };
    let sides = v.start.map(|start| wrap(b, key, end, start, child));
    b.wtns_return(sides.into_lanes());
}

fn leaf(
    b: &mut Builder<impl CallConvention>,
    path: Bits<256>,
    start: Bits<7>,
    payload: Bytes,
) -> ChildRef {
    let depth = b.literal(64);
    let remaining = depth.checked_sub(b, start);
    let key = compact(b, path, remaining, true);
    let value = encode(b, payload, false);
    let root = start.is_zero(b);
    node(b, &[key, value], root)
}

#[component(wtns_inputs=Visit::widths())]
pub fn sibling(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let [key, value, n] = proof::sibling::apply(b, []).map(|x| b.to_wtns(x));
    let key = b.typed(key);
    v.check(b, key);
    let n = b.typed::<8>(n);
    let limit = b.literal(128);
    let nil = b.literal(0);
    nil.assert_lt(b, n);
    n.assert_le(b, limit);
    let bits = n.pad_low::<11>(b);
    let unused = shr(b, value, bits.untyped());
    let clear = zero(b, 1024);
    assert_equal(b, unused, clear);
    let data = Bytes {
        data: value,
        len: n.zero_extend(b),
    };
    let sides = v.start.map(|start| leaf(b, key, start, data));
    b.wtns_return(sides.into_lanes());
}

// Only the authenticated terminal emits time zero. The clocked reads,
// writes and rollback rows must form a single chain ending at close_slot.
fn history(
    b: &mut Builder<impl Config>,
    domain: Wire,
    owner: Bits<160>,
    index: Bits<256>,
    old: Bits<256>,
) -> Bits<256> {
    let time = zero(b, 64);
    Channel::Slot.send(
        b,
        &[
            domain,
            owner.untyped(),
            index.untyped(),
            time,
            old.untyped(),
        ],
    );
    let word = close_history(b, domain, owner.untyped(), index.untyped());
    b.typed(word)
}

#[component(wtns_inputs=Visit::widths())]
pub fn storage(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let (old_side, fresh) = v.scope.split::<1, 1>(b);
    old_side.xor(b, fresh).require(b);
    let [slot, old] = proof::slot::apply(b, []).map(|x| b.to_wtns(x));
    let path = secure_key(b, slot);
    let path = b.typed(path);
    v.check(b, path);
    let domain = crate::storage::storage_domain(b, fresh.untyped());
    let old = b.typed(old);
    let new = history(b, domain, v.owner, b.typed(slot), old);
    let refs: [ChildRef; 2] = std::array::from_fn(|i| {
        let word = [old, new][i];
        let present = word.is_zero(b).not(b);
        let scalar = integer(b, word.untyped());
        leaf(b, path, v.start[i], scalar).present(b, present)
    });
    b.wtns_return(refs.into_lanes());
}

/// The storage channel carries full words. Check the canonical widths of
/// the presence flag and nonce on each side before encoding its leaf.
#[derive(Clone, Copy, Lanes)]
struct AccountWords {
    exists: Bits<256>,
    nonce: Bits<256>,
    balance: Bits<256>,
    code_hash: Bits<256>,
}

impl AccountWords {
    fn updated(self, b: &mut Builder<impl Config>, domain: Wire, address: Bits<160>) -> Self {
        use crate::account::{BALANCE, CODE_HASH, NONCE, PRESENT};
        let mut field = |index, old| {
            let index = b.literal(index);
            history(b, domain, address, index, old)
        };
        Self {
            exists: field(PRESENT.index(), self.exists),
            nonce: field(NONCE.index(), self.nonce),
            balance: field(BALANCE.index(), self.balance),
            code_hash: field(CODE_HASH.index(), self.code_hash),
        }
    }

    fn leaf(
        self,
        b: &mut Builder<impl CallConvention>,
        path: Bits<256>,
        start: Bits<7>,
        storage_root: Bits<256>,
    ) -> ChildRef {
        let present = self.exists.low::<1>(b);
        let canonical = present.zero_extend(b);
        self.exists.assert_equal(b, canonical);
        let (_, high) = self.nonce.split::<64, 192>(b);
        let clear = b.literal(0);
        high.assert_equal(b, clear);
        let none = b.literal(0);
        let empty = ChildRef::empty(b).root(b);
        for (value, default) in [
            (self.nonce, none),
            (self.balance, none),
            (self.code_hash, none),
            (storage_root, empty),
        ] {
            let checked = present.select(b, value, default);
            checked.assert_equal(b, value);
        }
        let raw = b.apply(crate::bytes::swap_bytes, self.code_hash.untyped());
        let fields = [
            integer(b, self.nonce.untyped()),
            integer(b, self.balance.untyped()),
            digest_field(b, storage_root),
            digest_field(b, b.typed(raw)),
        ];
        let body = concat(b, &fields);
        let payload = encode(b, body, true);
        leaf(b, path, start, payload).present(b, present)
    }
}

#[component(wtns_inputs=Visit::widths())]
pub fn account(b: &mut Builder) {
    let v: Visit = b.input_lanes(0);
    let accounts = b.literal(0);
    v.scope.assert_equal(b, accounts);
    let [addr, exists, nonce, balance, code] = proof::account::apply(b, []).map(|x| b.to_wtns(x));
    let path = secure_key(b, addr);
    let path = b.typed(path);
    v.check(b, path);
    let addr = b.typed(addr);
    let old = AccountWords::from_lanes([exists, nonce, balance, code]);
    let domain = Table::Account.persistent_domain(b);
    let new = old.updated(b, domain, addr);
    // Keep the old and fresh tries disjoint. An opaque original root can
    // remain unopened even if the entire namespace is discarded.
    let field = b.literal(crate::account::CREATION_TX.index());
    let clear = b.literal(0);
    let marker = history(b, domain, addr, field, clear);
    let marker = marker.checked_narrow::<24>(b);
    let unchanged = marker.is_zero(b);
    let storage = b.literal(1);
    let [initial, updated] = roots(b, storage, addr);
    let replacement = b.literal(2);
    let [empty, fresh] = roots(b, replacement, addr);
    let nil = ChildRef::empty(b).root(b);
    empty.assert_equal(b, nil);
    let inactive = unchanged.select(b, fresh, nil);
    inactive.assert_equal(b, nil);
    let final_root = unchanged.select(b, updated, fresh);
    let refs = [
        old.leaf(b, path, v.start[0], initial),
        new.leaf(b, path, v.start[1], final_root),
    ];
    b.wtns_return(refs.into_lanes());
}

// Block inputs and ordered body lists live outside the state component registry.
pub mod ordered;
pub(crate) mod raw;

// Lengths, status and chain IDs have at most eight bytes before RLP encoding.
pub(crate) fn index_chunk(b: &mut Builder<impl Config>, x: Wire) -> Chunk {
    assert!(x.bits() <= 64);
    let Bytes { data, len } = integer(b, x);
    Chunk::padded(resize(b, data, 256), len.low::<6>(b).untyped())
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
    account_roots(b)
}
