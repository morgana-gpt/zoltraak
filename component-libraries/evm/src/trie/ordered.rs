//! Block tries keyed by the canonical RLP encoding of a zero-based index.
//! Emit leaves in execution order. One final walk per list binds the
//! compressed suffixes to the actual branch positions and consumes every
//! leaf exactly once, including short embedded children.
use super::*;
use crate::{
    Clock,
    bytes::swap_bytes,
    keccak::Keccak256,
    transaction::rlp::{Range, length_prefix},
};

#[doc(hidden)]
pub mod plan;
pub(crate) use plan::Pending;

// Reuse the 16-way branch from TRIE and the length encoder from TRANSACTIONS.
component_registry!(pub ORDERED:[empty,terminal,fork_list,prefixes]);

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum List {
    Transactions,
    Receipts,
    Withdrawals,
}

impl List {
    fn tag(self, b: &mut Builder<impl Config>) -> Wire {
        b.constant(8, &[self as u64])
    }
    /// Each item is an encoded envelope, receipt or withdrawal list (at
    /// least two bytes). Send indices 0..count and then call root once.
    pub fn include<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        index: Wire,
        count: Wire,
        data: Range,
    ) {
        let b = call.clock().b;
        let size = data.len(b).untyped();
        let (leaf, hash) = self.begin(b, index, count, size);
        let hash = data.absorb(call, hash);
        leaf.finish(call.clock().b, hash);
    }

    pub(crate) fn begin(
        self,
        b: &mut Builder<impl CallConvention>,
        index: Wire,
        count: Wire,
        size: Wire,
    ) -> (Leaf, Keccak256) {
        let tree = self.tag(b);
        assert_lt(b, index.expect_width(32), count.expect_width(32));
        let [depth] = plan::path_start::apply(b, [index, count]);
        let depth = b.to_wtns(depth);
        let [header, n, len] = b.call_sync(id!(prefixes), &[index, depth, size], [256, 6, 32]);
        let mut hash = Keccak256::new(b);
        hash.update(b, Chunk::padded(header, n));
        (
            Leaf {
                tree,
                index,
                depth,
                len,
            },
            hash,
        )
    }

    /// The returned root uses EVM integer order.
    pub fn root(self, b: &mut Builder<impl CallConvention>) -> Wire {
        let tag = self.tag(b);
        plan::prepare::apply(b, [tag]);
        let depth = zero(b, 7);
        let prefix = zero(b, 256);
        let result = visit(b, tag, prefix, depth).root(b);
        b.apply(swap_bytes, result)
    }
}

pub(crate) struct Leaf {
    tree: Wire,
    index: Wire,
    depth: Wire,
    len: Wire,
}

impl Leaf {
    pub(crate) fn finish(self, b: &mut Builder<impl Config>, hash: Keccak256) {
        let Self {
            tree,
            index,
            depth,
            len,
        } = self;
        let full = b.constant(32, &[32]);
        let (_, short) = overflowing_sub(b, len, full);
        let root = is_zero(b, depth);
        let child = b.apply(not, root);
        let inline = b.and(short, child);
        // For a short node the first rate block has never been permuted.
        let raw = hash.buffered_prefix(b).untyped();
        let digest = hash.finish(b);
        let bytes = select(b, inline, raw, digest);
        let n = select(b, inline, len, full);
        let n = resize(b, n, 16);
        plan::record::apply(b, [tree, index, bytes, n]);
        Channel::IndexedLeaf.send(b, &[tree, index, depth, bytes, n]);
    }
}

// Key left aligned, total nibble count and shift to right-align the key.
fn path(b: &mut Builder<impl Config>, index: Wire) -> (Wire, Wire, Wire) {
    let chunk = index_chunk(b, index);
    let len = chunk.len_bytes();
    let key = b.apply(swap_bytes, chunk.word());
    let n = b.apply(zero_ext_low, (len, 7));
    let full = b.constant(6, &[32]);
    let pad = checked_sub(b, full, len);
    let bits = b.apply(zero_ext_low, (pad, 9));
    (key, n, bits)
}

#[component(wtns_inputs=[32,7,32])]
pub fn prefixes(b: &mut Builder) {
    let [index, depth, size] = std::array::from_fn(|i| b.wtns_input(i));
    let two = b.constant(32, &[2]);
    assert_le(b, two, size);
    let (key, n, bits) = path(b, index);
    let suffix = checked_sub(b, n, depth);
    let right = shr(b, key, bits);
    let Bytes(raw, bytes) = compact(b, right, suffix, true);
    let value = length_prefix(b, size, false);
    let value_len = value.size(b).untyped();
    let key_len = resize(b, bytes, 32);
    let fields = checked_add(b, key_len, value_len);
    let payload = checked_add(b, size, fields);
    let list = length_prefix(b, payload, true);
    let list_len = list.size(b).untyped();
    let total = checked_add(b, payload, list_len);
    let hdr = |b: &mut Builder<_>, x: Chunk| {
        Bytes(
            x.word.low::<40>(b).untyped(),
            x.len.zero_extend::<16>(b).untyped(),
        )
    };
    let outer = hdr(b, list);
    let path = Bytes(resize(b, raw, 64), bytes);
    let inner = hdr(b, value);
    let Bytes(header, n) = concat(b, &[outer, path, inner]);
    let header = resize(b, header, 256);
    let n = resize(b, n, 6);
    b.wtns_return([header, n, total]);
}

const VISIT_LIST: [usize; 3] = [8, 256, 7];

fn visit(b: &mut Builder<impl CallConvention>, tree: Wire, prefix: Wire, depth: Wire) -> Ref {
    let [kind] = plan::kind::apply(b, []);
    let kind = b.to_wtns(kind);
    let (is_leaf, split_more) = b.apply(split, (kind, 1));
    let terminal = select(b, is_leaf, id!(terminal), id!(empty));
    let target = select(b, split_more, id!(fork_list), terminal);
    let [bytes, len] = b.call_sync(target, &[tree, prefix, depth], [256, 16]);
    Ref { bytes, len }
}

#[component(wtns_inputs=VISIT_LIST)]
pub fn empty(b: &mut Builder) {
    let bytes = zero(b, 256);
    let len = zero(b, 16);
    b.wtns_return([bytes, len]);
}

#[component(wtns_inputs=VISIT_LIST)]
pub fn terminal(b: &mut Builder) {
    let [tree, prefix, depth] = std::array::from_fn(|i| b.wtns_input(i));
    let [index, bytes, len] = plan::reference::apply(b, []).map(|v| b.to_wtns(v));
    let (key, _, _) = path(b, index);
    let expected = top(b, key, depth);
    assert_equal(b, prefix, expected);
    Channel::IndexedLeaf.receive(b, &[tree, index, depth, bytes, len]);
    b.wtns_return([bytes, len]);
}

#[component(wtns_inputs=VISIT_LIST)]
pub fn fork_list(b: &mut Builder) {
    let [tree, ancestor, start] = std::array::from_fn(|i| b.wtns_input(i));
    let [key, depth] = plan::split_at::apply(b, []).map(|v| b.to_wtns(v));
    let key = b.apply(zero_ext_low, (key, 256));
    let expected = top(b, key, start);
    assert_equal(b, ancestor, expected);
    assert_le(b, start, depth);
    let next = checked_increment(b, depth);
    let max = b.constant(7, &[10]);
    assert_le(b, next, max);
    let prefix = top(b, key, depth);
    let base = b.apply(shift_up, (prefix, 4));
    let mut args = vec![prefix, depth, start];
    for i in 0..16 {
        let digit = b.constant(256, &[i, 0, 0, 0]);
        let path = b.apply(xor, (base, digit));
        let child = visit(b, tree, path, next);
        args.extend([child.bytes, child.len]);
    }
    let out = b.call_sync(id!(super::branch), &args, [256, 16]);
    b.wtns_return(out);
}
