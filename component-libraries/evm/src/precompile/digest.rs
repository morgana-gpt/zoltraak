//! Shared 64-byte traversal and padding for SHA-256 and RIPEMD-160.
//! Byte zero of a block is low. The two compression functions choose
//! their message word order and keep the chaining words in order.
use super::*;
use crate::{Clock, Clocked, TailOnly};
use rcs::dsl::build::{
    U, affine, component_registry,
    helpers::{equals, zero},
    id, scoped,
};

pub mod ripemd;
pub mod sha;

component_registry!(pub DIGESTS: [
    sha256, ripemd160, step, done, sha::compress, ripemd::compress
]);

#[component(wtns_inputs = HOT_WIDTHS)]
pub fn sha256<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), true);
    b.wtns_return([]);
}

#[component(wtns_inputs = HOT_WIDTHS)]
pub fn ripemd160<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), false);
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>, sha: bool) {
    let (base, rate) = if sha { (60, 12) } else { (600, 120) };
    let Some(len) = ctx.priced_input(base, rate) else {
        return C::exit(ctx, Outcome::Fault, None);
    };
    let [_, a, c, d] = ctx.hot.pack(ctx.b);
    let variant = ctx.b.constant(1, &[sha as u64]);
    let first = zero(ctx.b, 21);
    let iv = if sha { sha::IV } else { ripemd::IV };
    let words = iv.map(|n| ctx.b.constant(32, &[n.into()]));
    let state = join_words(ctx.b, &words);
    let [digest] = ctx.call_clocked(id!(step), &[a, c, d, variant, len, first, state], [256]);
    let raw = if sha {
        sha_bytes(ctx.b, digest)
    } else {
        let low = ctx.b.apply(split, (digest, 160)).0;
        ctx.b.apply(zero_ext_low, (low, 256))
    };
    ctx.finish_words([raw]);
}

pub(crate) fn sha_bytes(b: &mut Builder<impl Config>, digest: Wire) -> Wire {
    let words = unpack::<8>(b, digest).map(|x| b.apply(swap32, x));
    join_words(b, &words)
}

/// EIP-4844 hashes exactly one compressed G1 point. The caller supplies
/// the raw bytes, first byte low. Return the versioned hash as a number.
pub(super) fn versioned_hash<C: OpcodeRunner>(ctx: &mut Context<C>, commitment: Wire) -> Wire {
    let words = sha::IV.map(|x| ctx.b.constant(32, &[x.into()]));
    let init = join_words(ctx.b, &words);
    let tail = ctx.b.constant(128, &[0x80, 384_u64.swap_bytes()]);
    let block = ctx.b.apply(join, (width(commitment, 384), tail));
    let [digest] = ctx.call_tail_only(id!(sha::compress), &[init, block], [256]);
    let raw = sha_bytes(ctx.b, digest);
    let suffix = ctx.b.apply(split, (raw, 8)).1;
    let version = ctx.b.constant(8, &[1]);
    let bytes = ctx.b.apply(join, (version, suffix));
    ctx.b.apply(crate::bytes::swap_bytes, bytes)
}

// Block n/64 gets the delimiter, block (n+8)/64 gets the length. The
// blocks differ precisely when the last fragment contains 56..63 bytes.
#[scoped]
pub(crate) fn pad(b: &mut Builder, data: Wire, sha: Wire, len: Wire, index: Wire) -> (Wire, Wire) {
    let n = b.apply(zero_ext_high, (len, 27));
    let (lane, delim) = b.apply(split, (n, 6));
    let eight = b.constant(27, &[8]);
    let plus = checked_add(b, n, eight);
    let last = b.apply(split, (plus, 6)).1;
    let first_pad = equals(b, delim, index);
    let final_block = equals(b, last, index);
    let marker = b.apply(zero_ext_low, (first_pad, 8));
    let marker = b.apply(zero_ext_high, (marker, 512));
    let shift = b.apply(zero_ext_low, (lane, 9));
    let marker = shl(b, marker, shift);
    let data = b.apply(xor, (data, marker));
    let bits = b.apply(zero_ext_low, (len, 29));
    let bits = b.apply(zero_ext_high, (bits, 64));
    let big = b.apply(swap64, bits);
    let bits = select(b, sha, big, bits);
    let none = zero(b, 64);
    let tail = select(b, final_block, bits, none);
    let suffix = b.apply(zero_ext_low, (tail, 512));
    (b.apply(xor, (data, suffix)), b.apply(not, final_block))
}

#[component(wtns_inputs=[64,64,59,1,26,21,256,64,40])]
pub fn step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let [a, c, d, sha, len, index, state] = std::array::from_fn(|i| b.wtns_input(i));
    let offset = b.apply(zero_ext_low, (index, 27));
    let offset = b.apply(zero_ext_high, (offset, 256));
    let mut data = zero(b, 512);
    let mut call = Clocked::receive(b);
    call.with_memory([a, c, d], |ctx| {
        data = ctx.calldata().read_bytes(offset, 64)
    });
    let (block, more) = pad(call.b, data, sha, len, index);
    let worker = select(call.b, sha, id!(sha::compress), id!(ripemd::compress));
    let [state] = call.call_tail_only(worker, &[state, block], [256]);
    let next = bump(call.b, index);
    call.finish_loop(
        more,
        &[a, c, d, sha, len, next, state],
        (id!(done), &[state]),
        [256],
    );
}

#[component(wtns_inputs=[256,64,40])]
pub fn done(b: &mut Builder) {
    let state = b.wtns_input(0);
    Clocked::receive(b).reply([state]);
}

#[affine]
pub fn swap32(x: U<32>) -> U<32> {
    U::from_words([(x.words()[0] as u32).swap_bytes() as u64])
}
#[affine]
pub fn swap64(x: U<64>) -> U<64> {
    U::from_words([x.words()[0].swap_bytes()])
}

fn unpack<const N: usize>(b: &mut Builder<impl Config>, mut x: Wire) -> [Wire; N] {
    width(x, N * 32);
    std::array::from_fn(|i| {
        if i + 1 == N {
            x
        } else {
            let (word, rest) = b.apply(split, (x, 32));
            x = rest;
            word
        }
    })
}

fn sum(b: &mut Builder<impl Config>, xs: &[Wire]) -> Wire {
    xs[1..].iter().fold(xs[0], |x, &y| word_sum(b, x, y))
}
fn xor3(b: &mut Builder<impl Config>, x: Wire, y: Wire, z: Wire) -> Wire {
    let u = b.apply(xor, (x, y));
    b.apply(xor, (u, z))
}
fn choose(b: &mut Builder<impl Config>, x: Wire, y: Wire, z: Wire) -> Wire {
    let d = b.apply(xor, (y, z));
    let d = b.and(x, d);
    b.apply(xor, (z, d))
}
