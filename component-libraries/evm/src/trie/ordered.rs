//! Block tries keyed by the canonical RLP encoding of a zero-based index.
//! Emit leaves in execution order. One final walk per list binds the
//! compressed suffixes to the actual branch positions and consumes every
//! leaf exactly once, including short embedded children.
use super::*;
use crate::{
    Clock,
    bytes::swap_bytes,
    channels::Channel,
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
    fn tag(self, b: &mut Builder<impl Config>) -> Bits<8> {
        b.literal(self as u64)
    }

    /// Each item is an encoded envelope, receipt or withdrawal list (at
    /// least two bytes). Send indices 0..count and then call root once.
    pub fn include<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        index: Bits<32>,
        count: Bits<32>,
        data: Range,
    ) {
        let b = call.clock().b;
        let size = data.len(b);
        let (leaf, hash) = self.begin(b, index, count, size);
        let hash = data.absorb(call, hash);
        leaf.finish(call.clock().b, hash);
    }

    pub(crate) fn begin(
        self,
        b: &mut Builder<impl CallConvention>,
        index: Bits<32>,
        count: Bits<32>,
        size: Bits<32>,
    ) -> (Leaf, Keccak256) {
        let tree = self.tag(b);
        index.assert_lt(b, count);
        let [depth] = plan::path_start::apply(b, [index.untyped(), count.untyped()]);
        let depth = b.to_wtns(depth);
        let depth = b.typed(depth);
        let header: Header = b.call_sync_record(id!(prefixes), Prefixes { index, depth, size });
        let mut hash = Keccak256::new(b);
        hash.update(
            b,
            Chunk {
                word: header.word,
                len: header.len,
            },
        );
        (
            Leaf {
                tree,
                index,
                depth,
                len: header.total,
            },
            hash,
        )
    }

    /// The returned root uses EVM integer order.
    pub fn root(self, b: &mut Builder<impl CallConvention>) -> Bits<256> {
        let tree = self.tag(b);
        plan::prepare::apply(b, [tree.untyped()]);
        let depth = b.literal(0);
        let prefix = b.literal(0);
        let result = ListVisit {
            tree,
            prefix,
            depth,
        }
        .call(b)
        .root(b);
        let word = b.apply(swap_bytes, result.untyped());
        b.typed(word)
    }
}

pub(crate) struct Leaf {
    tree: Bits<8>,
    index: Bits<32>,
    depth: Bits<7>,
    len: Bits<32>,
}

#[derive(Lanes)]
struct IndexedLeaf {
    tree: Bits<8>,
    index: Bits<32>,
    depth: Bits<7>,
    child: ChildRef,
}

impl Leaf {
    pub(crate) fn finish(self, b: &mut Builder<impl Config>, hash: Keccak256) {
        let Self {
            tree,
            index,
            depth,
            len,
        } = self;
        let full = b.literal(32);
        let (_, short) = len.overflowing_sub(b, full);
        let child = depth.is_zero(b).not(b);
        let inline = short.and(b, child);
        // For a short node the first rate block has never been permuted.
        let raw = hash.buffered_prefix(b);
        let digest = hash.finish(b);
        let bytes = inline.select(b, raw, b.typed(digest));
        let len = inline.select(b, len, full).low::<16>(b);
        plan::record::apply(
            b,
            [
                tree.untyped(),
                index.untyped(),
                bytes.untyped(),
                len.untyped(),
            ],
        );
        let leaf = IndexedLeaf {
            tree,
            index,
            depth,
            child: ChildRef { bytes, len },
        };
        Channel::IndexedLeaf.send(b, &leaf.into_lanes());
    }
}

// Key left aligned, total nibble count and shift to right-align the key.
fn path(b: &mut Builder<impl Config>, index: Bits<32>) -> (Bits<256>, Bits<7>, Bits<9>) {
    let chunk = index_chunk(b, index.untyped());
    let key = b.apply(swap_bytes, chunk.word());
    let n = chunk.len.pad_low(b);
    let full = b.literal(32);
    let pad = full.checked_sub(b, chunk.len);
    let bits = pad.pad_low(b);
    (b.typed(key), n, bits)
}

#[derive(Lanes)]
struct Prefixes {
    index: Bits<32>,
    depth: Bits<7>,
    size: Bits<32>,
}

#[derive(Lanes)]
struct Header {
    word: Bits<256>,
    len: Bits<6>,
    total: Bits<32>,
}

#[component(wtns_inputs=Prefixes::widths())]
pub fn prefixes(b: &mut Builder) {
    let Prefixes { index, depth, size } = b.input_lanes(0);
    let two = b.literal(2);
    two.assert_le(b, size);
    let (key, n, bits) = path(b, index);
    let suffix = n.checked_sub(b, depth);
    let right = shr(b, key.untyped(), bits.untyped());
    let compact = compact(b, b.typed(right), suffix, true);
    let value = length_prefix(b, size.untyped(), false);
    let value_len = value.size(b);
    let key_len = compact.len.zero_extend::<32>(b);
    let fields = key_len.checked_add(b, value_len);
    let payload = size.checked_add(b, fields);
    let list = length_prefix(b, payload.untyped(), true);
    let list_len = list.size(b);
    let total = payload.checked_add(b, list_len);
    let hdr = |b: &mut Builder<_>, x: Chunk| Bytes {
        data: x.word.low::<40>(b).untyped(),
        len: x.len.zero_extend(b),
    };
    let outer = hdr(b, list);
    let path = Bytes {
        data: resize(b, compact.data, 64),
        len: compact.len,
    };
    let inner = hdr(b, value);
    let header = concat(b, &[outer, path, inner]);
    let word = resize(b, header.data, 256);
    let out = Header {
        word: b.typed(word),
        len: header.len.low(b),
        total,
    };
    b.wtns_return(out.into_lanes());
}

#[derive(Lanes)]
struct ListVisit {
    tree: Bits<8>,
    prefix: Bits<256>,
    depth: Bits<7>,
}

impl ListVisit {
    fn call(self, b: &mut Builder<impl CallConvention>) -> ChildRef {
        let [kind] = plan::kind::apply(b, []);
        let kind = b.to_wtns(kind);
        let (is_leaf, split_more) = b.apply(split, (kind, 1));
        let terminal = select(b, is_leaf, id!(terminal), id!(empty));
        let target = select(b, split_more, id!(fork_list), terminal);
        b.call_sync_record(target, self)
    }
}

#[component(wtns_inputs=ListVisit::widths())]
pub fn empty(b: &mut Builder) {
    let empty = ChildRef::empty(b);
    b.wtns_return(empty.into_lanes());
}

#[component(wtns_inputs=ListVisit::widths())]
pub fn terminal(b: &mut Builder) {
    let ListVisit {
        tree,
        prefix,
        depth,
    } = b.input_lanes(0);
    let [index, bytes, len] = plan::reference::apply(b, []).map(|v| b.to_wtns(v));
    let index = b.typed(index);
    let (key, _, _) = path(b, index);
    let expected = top(b, key, depth);
    prefix.assert_equal(b, expected);
    let child = ChildRef {
        bytes: b.typed(bytes),
        len: b.typed(len),
    };
    let leaf = IndexedLeaf {
        tree,
        index,
        depth,
        child,
    };
    Channel::IndexedLeaf.receive(b, &leaf.into_lanes());
    b.wtns_return(child.into_lanes());
}

#[component(wtns_inputs=ListVisit::widths())]
pub fn fork_list(b: &mut Builder) {
    let parent: ListVisit = b.input_lanes(0);
    let [key, depth] = plan::split_at::apply(b, []).map(|v| b.to_wtns(v));
    let key = b.typed::<64>(key).pad_low(b);
    let fork_point = Split::checked(b, key, parent.prefix, parent.depth, b.typed(depth), 10);
    let children = fork_point.children(b, |b, prefix| {
        ListVisit {
            tree: parent.tree,
            prefix,
            depth: fork_point.next,
        }
        .call(b)
    });
    let merge = fork_point.merge(parent.depth, children);
    let out: ChildRef = b.call_sync_record(id!(super::branch), merge);
    b.wtns_return(out.into_lanes());
}
