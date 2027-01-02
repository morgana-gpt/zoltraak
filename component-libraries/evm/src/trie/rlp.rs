//! Canonical RLP from constrained fields. Byte zero is low, lengths are
//! 16-bit byte counts, and spare bytes in every variable field are zero.
use super::*;
use crate::{
    bytes::{swap_bytes, write::place},
    keccak::bounded,
    opcodes::word::leading_zeros_and_exp_cost,
};

/// Storage capacity varies with the RLP field. The length is always in bytes.
#[derive(Clone, Copy)]
pub(super) struct Bytes {
    pub data: Wire,
    pub len: Bits<16>,
}

fn fixed(b: &mut Builder<impl Config>, data: Wire) -> Bytes {
    Bytes {
        data,
        len: b.literal((data.bits() / 8) as u64),
    }
}

impl Bytes {
    /// Both the small-field and branch encoders place the right field at
    /// the end of the left one. The shift strategy depends on the capacity.
    pub(super) fn merge(self, b: &mut Builder<impl Config>, right: Self, shifted: Wire) -> Self {
        let width = self.data.bits() + right.data.bits();
        let data = resize(b, shifted, width);
        let left = resize(b, self.data, width);
        Self {
            data: b.apply(xor, (left, data)),
            len: self.len.checked_add(b, right.len),
        }
    }
}

pub(super) fn append(b: &mut Builder<impl Config>, left: Bytes, right: Bytes) -> Bytes {
    let k = (left.data.bits() / 8).ilog2() as usize + 1;
    let offset = b.apply(split, (left.len.untyped(), k)).0;
    let shifted = place(b, right.data, offset);
    left.merge(b, right, shifted)
}

// A balanced tree keeps large shifts near the top of a 16-way branch.
pub(super) fn concat(b: &mut Builder<impl Config>, fields: &[Bytes]) -> Bytes {
    if fields.len() == 1 {
        return fields[0];
    }
    let (l, r) = fields.split_at(fields.len() / 2);
    let left = concat(b, l);
    let right = concat(b, r);
    append(b, left, right)
}

pub(super) fn encode(b: &mut Builder<impl Config>, v: Bytes, list: bool) -> Bytes {
    let prefix = header(b, v.len, (!list).then_some(v.data));
    append(b, prefix, v)
}

pub(super) fn header(b: &mut Builder<impl Config>, n: Bits<16>, string: Option<Wire>) -> Bytes {
    let base = if string.is_none() { 0xc0 } else { 0x80 };
    let one = b.literal(1);
    let zero = b.literal(0);
    let (lo, hi) = n.split::<8, 8>(b);
    let small = hi.is_zero(b);
    let limit = b.literal(56);
    let (_, short) = n.overflowing_sub(b, limit);
    let two = b.literal(2);
    let long_size = small.select(b, one, two);
    let bias = b.literal(55);
    let long = bias.checked_add(b, long_size);
    let code = short.select(b, n, long);
    let base = b.literal(base);
    let tag = base.checked_add(b, code).low::<8>(b);
    let swapped = hi.join(b, lo);
    let length = small.select(b, n, swapped);
    let extra = short.select(b, zero, length);
    let hdr = tag.join::<16, 24>(b, extra);
    let size = short.select(b, zero, long_size);
    let size = one.checked_add(b, size);
    if let Some(data) = string {
        let single = n.equals(b, one);
        let high = b.apply(broadcast, (data, 7, 1));
        let low = b.typed::<1>(high).not(b);
        let bare = single.and(b, low);
        let none = b.literal(0);
        Bytes {
            data: bare.select(b, none, hdr).untyped(),
            len: bare.select(b, zero, size),
        }
    } else {
        Bytes {
            data: hdr.untyped(),
            len: size,
        }
    }
}

// Input is an EVM integer. Strip exactly its leading zero bytes.
pub(super) fn integer(b: &mut Builder<impl Config>, x: Wire) -> Bytes {
    let x = resize(b, x, 256);
    let (lz, _) = leading_zeros_and_exp_cost(b, x);
    let skip = b.apply(split, (lz, 3)).1;
    let amount = b.apply(zero_ext_low, (skip, 9));
    let raw = b.apply(swap_bytes, x);
    let data = shr(b, raw, amount);
    let n = b.literal::<16>(32);
    let skip = resize(b, skip, 16);
    let len = n.checked_sub(b, b.typed(skip));
    encode(b, Bytes { data, len }, false)
}

pub(super) fn digest_field(b: &mut Builder<impl Config>, raw: Bits<256>) -> Bytes {
    let tag = b.literal::<8>(0xa0);
    let field = tag.join::<256, 264>(b, raw);
    fixed(b, field.untyped())
}

// Key is right aligned. Retain its final n nibbles and prepend the flags.
pub(super) fn compact(
    b: &mut Builder<impl Config>,
    key: Bits<256>,
    n: Bits<7>,
    leaf: bool,
) -> Bytes {
    let (odd, whole) = n.split::<1, 6>(b);
    let max = b.literal(32);
    let skip = max.checked_sub(b, whole);
    let shift = skip.pad_low::<9>(b);
    let raw = b.apply(swap_bytes, key.untyped());
    let extra = b.apply(zero_ext_low, (raw, 264));
    let path = shr(b, extra, shift.untyped());
    let (first, tail) = b.typed::<264>(path).split::<8, 256>(b);
    let low = first.low::<4>(b);
    let clear = b.literal(0);
    let digit = odd.select(b, low, clear);
    let kind = b.constant(3, &[leaf as u64]);
    let data = join_words(b, &[digit.untyped(), odd.untyped(), kind, tail.untyped()]);
    let whole = whole.zero_extend::<16>(b);
    let len = whole.checked_increment(b);
    encode(b, Bytes { data, len }, false)
}

pub(super) fn secure_key(b: &mut Builder<impl CallConvention>, key: Wire) -> Wire {
    let n = key.bits();
    let key = resize(b, key, 256);
    let raw = b.apply(swap_bytes, key);
    let raw = b.apply(shift_down, (raw, 256 - n));
    let input = resize(b, raw, n);
    let digest = bounded::fixed(b, input);
    b.apply(swap_bytes, digest)
}

// A root is always hashed, even when a non-root child would be embedded.
pub(super) fn node(
    b: &mut Builder<impl CallConvention>,
    fields: &[Bytes],
    root: Bits<1>,
) -> ChildRef {
    let body = concat(b, fields);
    let encoded = encode(b, body, true);
    node_encoded(b, encoded, root)
}

pub(super) fn node_encoded(
    b: &mut Builder<impl CallConvention>,
    v: Bytes,
    root: Bits<1>,
) -> ChildRef {
    let digest = bounded::hash(b, v.data, v.len.untyped());
    let full = b.literal(32);
    let (_, short) = v.len.overflowing_sub(b, full);
    let child = root.not(b);
    let inline = short.and(b, child);
    let bytes = resize(b, v.data, 256);
    ChildRef {
        bytes: inline.select(b, b.typed(bytes), b.typed(digest)),
        len: inline.select(b, v.len, full),
    }
}

pub(super) fn child_field(b: &mut Builder<impl Config>, child: ChildRef) -> Bytes {
    let empty = child.len.is_zero(b);
    let inline = child.bytes.zero_extend::<264>(b);
    // Every empty reference has all-zero bytes. Toggle just the RLP tag.
    let tag = empty.pad_low::<8>(b).zero_extend(b);
    let data = tag.xor(b, inline);
    let one = b.literal(1);
    let len = empty.select(b, one, child.len);
    let digest = digest_field(b, child.bytes);
    let full = b.literal(32);
    let hashed = child.len.equals(b, full);
    Bytes {
        data: hashed.select(b, b.typed(digest.data), data).untyped(),
        len: hashed.select(b, digest.len, len),
    }
}

/// Network-order CREATE or CREATE2 preimage. For CREATE the largest
/// RLP payload is 21 address bytes plus nine encoded nonce bytes.
pub fn creation_address(
    b: &mut Builder<impl CallConvention>,
    owner: Wire,
    nonce: Wire,
    salt_and_hash: Option<(Wire, Wire)>,
) -> Wire {
    let high = b.apply(zero_ext_low, (owner.expect_width(160), 256));
    let raw = b.apply(swap_bytes, high);
    let owner = resize(b, raw, 160);
    let digest = if let Some((salt, digest)) = salt_and_hash {
        let ff = b.constant(8, &[255]);
        let salt = b.apply(swap_bytes, salt.expect_width(256));
        let digest = b.apply(swap_bytes, digest.expect_width(256));
        let data = join_words(b, &[ff, owner, salt, digest]);
        bounded::fixed(b, data)
    } else {
        let tag = b.constant(8, &[0x94]);
        let address = b.apply(join, (tag, owner));
        let scalar = integer(b, nonce.expect_width(64));
        let data = b.apply(join, (address, scalar.data));
        let n = b.literal(21);
        let len = n.checked_add(b, scalar.len);
        let list = encode(b, Bytes { data, len }, true);
        let raw = resize(b, list.data, 256);
        bounded::hash(b, raw, list.len.untyped())
    };
    let word = b.apply(swap_bytes, digest);
    resize(b, word, 160)
}
