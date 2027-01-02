//! Shared 64-byte traversal and padding for SHA-256 and RIPEMD-160.
//! Byte zero of a block is low. The two compression functions choose
//! their message word order and keep the chaining words in order.
use super::*;
use crate::{Bits, Clock, Clocked, TailOnly, clocked, hot::Registers};
use rcs::dsl::build::{CallConvention, Lanes, U, affine, component_registry, id, scoped};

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
    let input = HashInput {
        frame: ctx.hot.registers(ctx.b),
        sha: ctx.b.literal(sha as u64),
        bytes: ctx.b.typed(len),
        index: ctx.b.literal(0),
        state: initial_state(ctx.b, if sha { sha::IV } else { ripemd::IV }),
    };
    let digest: Bits<256> = ctx.call_record(id!(step), input);
    let raw = if sha {
        sha_bytes(ctx.b, digest)
    } else {
        digest.low::<160>(ctx.b).pad_low(ctx.b)
    };
    ctx.finish_words([raw.untyped()]);
}

#[derive(Lanes)]
struct HashInput {
    frame: Registers,
    sha: Bits<1>,
    bytes: Bits<26>,
    index: Bits<21>,
    state: Bits<256>,
}

#[derive(Lanes)]
struct Compression {
    state: Bits<256>,
    block: Bits<512>,
}

pub(crate) fn initial_state(b: &mut Builder<impl Config>, iv: [u32; 8]) -> Bits<256> {
    let words = iv.map(|n| b.literal::<32>(n.into()));
    b.pack_lanes(words)
}

pub(crate) fn sha_block<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    state: Bits<256>,
    block: Bits<512>,
) -> Bits<256> {
    call.call_tail_record(id!(sha::compress), Compression { state, block })
}

pub(crate) fn sha_bytes(b: &mut Builder<impl Config>, digest: Bits<256>) -> Bits<256> {
    let words = unpack::<8>(b, digest.untyped()).map(|x| b.apply(swap32, x));
    let raw = join_words(b, &words);
    b.typed(raw)
}

/// EIP-4844 hashes exactly one compressed G1 point. The caller supplies
/// the raw bytes, first byte low. Return the versioned hash as a number.
pub(super) fn versioned_hash<C: OpcodeRunner>(ctx: &mut Context<C>, commitment: Wire) -> Wire {
    let init = initial_state(ctx.b, sha::IV);
    let tail = ctx.b.constant(128, &[0x80, 384_u64.swap_bytes()]);
    let block = ctx.b.apply(join, (commitment.expect_width(384), tail));
    let block = ctx.b.typed(block);
    let digest = sha_block(ctx, init, block);
    let raw = sha_bytes(ctx.b, digest);
    let suffix = ctx.b.apply(split, (raw.untyped(), 8)).1;
    let version = ctx.b.constant(8, &[1]);
    let bytes = ctx.b.apply(join, (version, suffix));
    ctx.b.apply(crate::bytes::swap_bytes, bytes)
}

// Block n/64 gets the delimiter, block (n+8)/64 gets the length. The
// blocks differ precisely when the last fragment contains 56..63 bytes.
#[scoped]
pub(crate) fn pad(
    b: &mut Builder,
    data: Bits<512>,
    sha: Bits<1>,
    len: Bits<26>,
    index: Bits<21>,
) -> (Bits<512>, Bits<1>) {
    let n = len.zero_extend::<27>(b);
    let (lane, delim) = n.split::<6, 21>(b);
    let eight = b.literal(8);
    let plus = n.checked_add(b, eight);
    let last = plus.split::<6, 21>(b).1;
    let first_pad = delim.equals(b, index);
    let final_block = last.equals(b, index);
    let marker = first_pad.pad_low::<8>(b).zero_extend::<512>(b);
    let shift = lane.pad_low::<9>(b);
    let marker = shl(b, marker.untyped(), shift.untyped());
    let data = data.xor(b, b.typed(marker));
    let bits = len.pad_low::<29>(b).zero_extend::<64>(b);
    let big = b.apply(swap64, bits.untyped());
    let bits = sha.select(b, b.typed(big), bits);
    let none = b.literal(0);
    let tail = final_block.select(b, bits, none);
    let suffix = tail.pad_low(b);
    (data.xor(b, suffix), final_block.not(b))
}

#[component(wtns_inputs=clocked::<HashInput>())]
pub fn step<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let mut input: HashInput = b.input_lanes(0);
    let offset = input.index.pad_low::<27>(b).zero_extend::<256>(b);
    let mut call = Clocked::receive(b);
    let data = call.with_memory(input.frame, |ctx| {
        ctx.calldata().read_bytes(offset.untyped(), 64)
    });
    let data = call.b.typed(data);
    let (block, more) = pad(call.b, data, input.sha, input.bytes, input.index);
    let worker = select(
        call.b,
        input.sha.untyped(),
        id!(sha::compress),
        id!(ripemd::compress),
    );
    input.state = call.call_tail_record(
        worker,
        Compression {
            state: input.state,
            block,
        },
    );
    input.index = input.index.checked_increment(call.b);
    let digest = input.state;
    call.finish_loop(
        more.untyped(),
        &input.into_lanes(),
        (id!(done), &[digest.untyped()]),
        [256],
    );
}

#[component(wtns_inputs=clocked::<Bits<256>>())]
pub fn done(b: &mut Builder) {
    let (call, state) = Clocked::receive_record::<Bits<256>>(b);
    call.reply_record(state);
}

#[affine]
pub fn swap32(x: U<32>) -> U<32> {
    U::from_words([(x.words()[0] as u32).swap_bytes() as u64])
}
#[affine]
pub fn swap64(x: U<64>) -> U<64> {
    U::from_words([x.words()[0].swap_bytes()])
}

fn unpack<const N: usize>(b: &mut Builder<impl Config>, x: Wire) -> [Wire; N] {
    b.unpack_lanes::<[Bits<32>; N]>(x.expect_width(N * 32))
        .map(Bits::untyped)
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
