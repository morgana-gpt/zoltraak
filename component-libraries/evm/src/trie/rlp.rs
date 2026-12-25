//! Canonical RLP from constrained fields. Byte zero is low, lengths are
//! 16-bit byte counts, and spare bytes in every variable field are zero.
use super::*;
use crate::{
    bytes::{swap_bytes, write::place},
    keccak::Keccak256,
    opcodes::word::leading_zeros_and_exp_cost,
};

#[derive(Clone, Copy)]
pub(super) struct Bytes(pub Wire, pub Wire);

pub(super) fn num(b: &mut Builder<impl Config>, n: u64) -> Wire {
    b.constant(16, &[n])
}

fn fixed(b: &mut Builder<impl Config>, data: Wire) -> Bytes {
    Bytes(data, num(b, (data.bits() / 8) as u64))
}

fn append(b: &mut Builder<impl Config>, Bytes(a, n): Bytes, Bytes(c, m): Bytes) -> Bytes {
    let width = a.bits() + c.bits();
    let k = (a.bits() / 8).ilog2() as usize + 1;
    let offset = b.apply(split, (n, k)).0;
    let shifted = place(b, c, offset);
    let right = resize(b, shifted, width);
    let left = resize(b, a, width);
    Bytes(b.apply(xor, (left, right)), checked_add(b, n, m))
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
    let base = if list { 0xc0 } else { 0x80 };
    let one = num(b, 1);
    let zero16 = num(b, 0);
    let (lo, hi) = b.apply(split, (v.1, 8));
    let small = is_zero(b, hi);
    let limit = num(b, 56);
    let (_, short) = overflowing_sub(b, v.1, limit);
    let two = num(b, 2);
    let long_size = select(b, small, one, two);
    let bias = num(b, 55);
    let long = checked_add(b, bias, long_size);
    let code = select(b, short, v.1, long);
    let base = num(b, base);
    let tag = checked_add(b, base, code);
    let tag = resize(b, tag, 8);
    let swapped = b.apply(join, (hi, lo));
    let length = select(b, small, v.1, swapped);
    let extra = select(b, short, zero16, length);
    let hdr = b.apply(join, (tag, extra));
    let size = select(b, short, zero16, long_size);
    let size = checked_add(b, one, size);
    let header = if list {
        Bytes(hdr, size)
    } else {
        let single = eq(b, v.1, one);
        let high = b.apply(broadcast, (v.0, 7, 1));
        let low = b.apply(not, high);
        let bare = b.and(single, low);
        let none = zero(b, 24);
        Bytes(select(b, bare, none, hdr), select(b, bare, zero16, size))
    };
    append(b, header, v)
}

// Input is an EVM integer. Strip exactly its leading zero bytes.
pub(super) fn integer(b: &mut Builder<impl Config>, x: Wire) -> Bytes {
    let x = resize(b, x, 256);
    let (lz, _) = leading_zeros_and_exp_cost(b, x);
    let skip = b.apply(split, (lz, 3)).1;
    let amount = b.apply(zero_ext_low, (skip, 9));
    let raw = b.apply(swap_bytes, x);
    let data = shr(b, raw, amount);
    let n = num(b, 32);
    let skip = resize(b, skip, 16);
    let len = checked_sub(b, n, skip);
    encode(b, Bytes(data, len), false)
}

/// The minimal encoding of a u64 fits one absorption chunk.
pub(crate) fn index_chunk(b: &mut Builder<impl Config>, value: Wire) -> Chunk {
    assert!(value.bits()<=64);
    let Bytes(data,len)=integer(b,value);
    let word=resize(b,data,256);
    let len=resize(b,len,6);
    Chunk {word,len}
}

pub(super) fn digest_field(b: &mut Builder<impl Config>, raw: Wire) -> Bytes {
    let tag = b.constant(8, &[0xa0]);
    let field = b.apply(join, (tag, raw));
    fixed(b, field)
}

// key is right aligned. Retain its final n nibbles and prepend the flags.
pub(super) fn compact(b: &mut Builder<impl Config>, key: Wire, n: Wire, leaf: bool) -> Bytes {
    let (odd, whole) = b.apply(split, (n, 1));
    let max = b.constant(6, &[32]);
    let skip = checked_sub(b, max, whole);
    let shift = b.apply(zero_ext_low, (skip, 9));
    let raw = b.apply(swap_bytes, key);
    let extra = b.apply(zero_ext_low, (raw, 264));
    let path = shr(b, extra, shift);
    let (first, tail) = b.apply(split, (path, 8));
    let low = resize(b, first, 4);
    let clear = zero(b, 4);
    let digit = select(b, odd, low, clear);
    let kind = b.constant(3, &[leaf as u64]);
    let head = join_words(b, &[digit, odd, kind, tail]);
    let whole = resize(b, whole, 16);
    let len = bump(b, whole);
    encode(b, Bytes(head, len), false)
}

pub(super) fn hash(b: &mut Builder<impl CallConvention>, v: Bytes) -> Wire {
    let count = v.0.bits().div_ceil(256);
    let mut data = resize(b, v.0, count * 256);
    let mut words = Vec::with_capacity(count);
    while data.bits() > 256 {
        let (word, rest) = b.apply(split, (data, 256));
        words.push(word);
        data = rest;
    }
    words.push(data);
    let mut sponge = Keccak256::new(b);
    let len = resize(b, v.1, 32);
    sponge.update_words(b, &words, len);
    sponge.finish(b)
}

pub(super) fn secure_key(b: &mut Builder<impl CallConvention>, key: Wire) -> Wire {
    let n = key.bits();
    let key = resize(b, key, 256);
    let raw = b.apply(swap_bytes, key);
    let raw = b.apply(shift_down, (raw, 256 - n));
    let input = Bytes(raw, num(b, (n / 8) as u64));
    let digest = hash(b, input);
    b.apply(swap_bytes, digest)
}

// A root is always hashed, even when a non-root child would be embedded.
pub(super) fn node(b: &mut Builder<impl CallConvention>, fields: &[Bytes], root: Wire) -> Ref {
    let body = concat(b, fields);
    let v = encode(b, body, true);
    let digest = hash(b, v);
    let full = num(b, 32);
    let (_, short) = overflowing_sub(b, v.1, full);
    let child = b.apply(not, root);
    let inline = b.and(short, child);
    let bytes = resize(b, v.0, 256);
    Ref {
        bytes: select(b, inline, bytes, digest),
        len: select(b, inline, v.1, full),
    }
}

pub(super) fn child_field(b: &mut Builder<impl Config>, child: Ref) -> Bytes {
    let none = b.constant(264, &[128, 0, 0, 0, 0]);
    let empty = is_zero(b, child.len);
    let inline = resize(b, child.bytes, 264);
    let data = select(b, empty, none, inline);
    let one = num(b, 1);
    let len = select(b, empty, one, child.len);
    let digest = digest_field(b, child.bytes);
    let full = num(b, 32);
    let hashed = eq(b, child.len, full);
    Bytes(
        select(b, hashed, digest.0, data),
        select(b, hashed, digest.1, len),
    )
}

/// Network-order CREATE or CREATE2 preimage. For CREATE the largest
/// RLP payload is 21 address bytes plus nine encoded nonce bytes.
pub fn creation_address(
    b: &mut Builder<impl CallConvention>,
    owner: Wire,
    nonce: Wire,
    salt_and_hash: Option<(Wire, Wire)>,
) -> Wire {
    let high = b.apply(zero_ext_low, (width(owner, 160), 256));
    let raw = b.apply(swap_bytes, high);
    let owner = resize(b, raw, 160);
    let input = if let Some((salt, digest)) = salt_and_hash {
        let ff = b.constant(8, &[255]);
        let salt = b.apply(swap_bytes, width(salt, 256));
        let digest = b.apply(swap_bytes, width(digest, 256));
        let data = join_words(b, &[ff, owner, salt, digest]);
        fixed(b, data)
    } else {
        let tag = b.constant(8, &[0x94]);
        let address = b.apply(join, (tag, owner));
        let scalar = integer(b, width(nonce, 64));
        let body = b.apply(join, (address, scalar.0));
        let n = num(b, 21);
        let len = checked_add(b, n, scalar.1);
        let list = encode(b, Bytes(body, len), true);
        Bytes(resize(b, list.0, 256), list.1)
    };
    let digest = hash(b, input);
    let word = b.apply(swap_bytes, digest);
    resize(b, word, 160)
}
