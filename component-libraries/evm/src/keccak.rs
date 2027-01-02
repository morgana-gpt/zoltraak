//! Incremental legacy Keccak-256. Byte zero occupies the low eight bits of
//! every input and of the raw digest. Stack and account words are big-endian.
use crate::{
    Bits, Clock, Clocked, Context, MemoryRange, Wire,
    bytes::{
        stream::{PaidBytes, take_word},
        swap_bytes, write,
    },
    channels::*,
    clocked,
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, Lanes, component, component_registry, custom::keccak,
    helpers::*, id, primitives::*,
};

#[doc(hidden)]
pub mod bounded;

component_registry!(pub HASHING: [buffer, absorb, hash_step, hash_done, read_one, read_two]);

pub use crate::bytes::stream::{Chunk, read_one, read_two};

/// The unpermuted state already contains the buffered suffix, XORed into
/// its low bytes. Only a rate crossing invokes the permutation.
#[derive(Lanes)]
pub struct Keccak256 {
    state: Bits<1600>,
    used: Bits<8>,
}

impl Keccak256 {
    /// The first 32 buffered bytes equal the input prefix only while the
    /// caller proves the stream has not yet filled its first rate block.
    pub(crate) fn buffered_prefix(&self, b: &mut Builder<impl Config>) -> Bits<256> {
        self.state.low(b)
    }

    /// Absorb a sequence of witnessed words with one constrained byte
    /// length. All supplied bytes after that length must be zero.
    pub fn update_words(
        &mut self,
        b: &mut Builder<impl CallConvention>,
        words: &[Wire],
        len: Wire,
    ) {
        let mut left = b.typed::<32>(len);
        for &word in words {
            let (n, rest) = take_word(b, left);
            let chunk = Chunk::checked(b, word, n.untyped());
            self.update(b, chunk);
            left = rest;
        }
        let none = b.literal(0);
        left.assert_equal(b, none);
    }

    pub fn new(b: &mut Builder<impl Config>) -> Self {
        Self {
            state: b.literal(0),
            used: b.literal(0),
        }
    }

    pub fn update(&mut self, b: &mut Builder<impl CallConvention>, chunk: Chunk) {
        let n = chunk.len.zero_extend(b);
        let total = self.used.checked_add(b, n);
        let rate = b.literal(136);
        let (rest, partial) = total.overflowing_sub(b, rate);
        let target = select(b, partial.untyped(), id!(buffer), id!(absorb));
        let [state] = b.call_sync(
            target,
            &[self.state.untyped(), chunk.word(), self.used.untyped()],
            [1600],
        );
        self.state = b.typed(state);
        self.used = partial.select(b, total, rest);
    }

    /// Digest in byte order, first byte low. Always append one padding block,
    /// even if the preceding update filled the rate exactly.
    pub fn finish(self, b: &mut Builder<impl Config>) -> Wire {
        let rate = b.constant(8, &[136]);
        before(b, self.used.untyped(), rate);
        let position = bounded::position(b, self.used.untyped(), 8);
        let suffix = b.apply(bounded::byte_bits, (position, 0, 1088));
        let mut end = [0; 17];
        end[16] = 1 << 63;
        let end = b.constant(1088, &end);
        let block = b.apply(xor, (suffix, end));
        let padded = mix(b, self.state.untyped(), block);
        let out = b.keccak_f(id!(keccak), padded);
        b.apply(split, (out, 256)).0
    }

    pub fn finish_stack(self, b: &mut Builder<impl Config>) -> Wire {
        let digest = self.finish(b);
        b.apply(swap_bytes, digest)
    }
}

fn mix(b: &mut Builder<impl Config>, state: Wire, block: Wire) -> Wire {
    let block = b.apply(zero_ext_high, (block, 1600));
    b.apply(xor, (state, block))
}

// Split the 136 offsets into 17 whole lanes and an in-lane shift.
// Resolve the lane in the existing worker, so an update still costs one
// call and the caller's own conformations are independent of alignment.
fn update_state(b: &mut Builder<impl CallConvention>, crosses: bool) {
    let (offset, lane) = b.apply(split, (b.wtns_input(2), 3));
    let mut index = 0;
    for bit in (0..5).rev() {
        let flag = b.apply(broadcast, (lane, bit, 1));
        if b.decide(flag) {
            index |= 1 << bit;
        }
        if index == 16 {
            break;
        }
    }
    let actual = b.constant(5, &[index as u64]);
    assert_equal(b, lane, actual);
    let data = write::place(b, b.wtns_input(1), offset);
    let data = b.apply(zero_ext_high, (data, 1088 + 248));
    let data = b.apply(shift_up, (data, index * 64));
    let (block, spill) = b.apply(split, (data, 1088));
    let state = mix(b, b.wtns_input(0), block);
    let state = if crosses {
        b.keccak_f(id!(keccak), state)
    } else {
        state
    };
    // At most 31 bytes spill. The checked chunk is zero beyond its length.
    let out = mix(b, state, spill);
    b.wtns_return([out]);
}

#[component(wtns_inputs = [1600, 256, 8])]
pub fn buffer(b: &mut Builder) {
    update_state(b, false);
}

#[component(wtns_inputs = [1600, 256, 8])]
pub fn absorb(b: &mut Builder) {
    update_state(b, true);
}

#[derive(Lanes)]
struct HashStep {
    input: PaidBytes,
    hash: Keccak256,
}

impl<C: CallConvention> Context<'_, '_, C> {
    /// Hash a range already checked for expansion, returning an EVM stack word.
    pub fn keccak256(&mut self, range: MemoryRange) -> Wire {
        let input = PaidBytes::new(self, range);
        let hash = Keccak256::new(self.b);
        let empty = input.left.is_zero(self.b);
        let target = select(self.b, empty.untyped(), id!(hash_done), id!(hash_step));
        self.call_record::<Bits<256>>(target, HashStep { input, hash })
            .untyped()
    }
}

#[component(wtns_inputs = clocked::<HashStep>())]
pub fn hash_step(b: &mut Builder) {
    let (mut call, mut stream) = Clocked::receive_record::<HashStep>(b);
    let chunk = stream.input.take(&mut call);
    stream.hash.update(call.b, chunk);
    let again = stream.input.left.is_zero(call.b).not(call.b);
    call.finish_record::<Bits<256>>(again, stream, id!(hash_done));
}

#[component(wtns_inputs = clocked::<HashStep>())]
pub fn hash_done(b: &mut Builder) {
    let (call, stream) = Clocked::receive_record::<HashStep>(b);
    let digest = stream.hash.finish_stack(call.b);
    call.reply([digest]);
}
