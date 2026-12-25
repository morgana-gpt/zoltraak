//! Osaka's direct precompile addresses and runner-owned continuations.
//! Individual handlers supply their own gas and output constraints.
use crate::{
    Clock, Clocked, Context, HOT_WIDTHS, MemoryRange, OpcodeRunner, Outcome, Ram, Wire,
    account::{narrow, same},
    channels::*,
};
use rcs::dsl::build::{
    Builder, Config, U, advice, component, helpers::*, id, primitives::*, scoped,
};

pub mod batch;
pub mod blake2;
pub mod bls;
pub mod bn254;
pub mod curve;
pub mod digest;
pub mod modexp;
pub mod modular;
pub mod pairing;
pub mod signature;

#[doc(hidden)]
#[advice(pure)]
pub fn add_word<const N: usize>(x: U<N>, y: U<N>) -> U<N> {
    x + y
}

// Keep a hash round's output in a single word of witness. When only
// wrapping sums are needed we can witness the sum instead of the carry
// without extra rows. The low carry is zero and every other bit is the
// preceding majority. The shift discards carry out of the highest bit.
#[scoped]
fn word_sum(b: &mut Builder, x: Wire, y: Wire) -> Wire {
    let [value] = add_word::apply(b, [x, y]);
    let result = b.to_wtns(value);
    let parity = b.apply(xor, (x, y));
    let carry = b.apply(xor, (result, parity));
    let [a, d, c] = [x, y, carry].map(|v| b.apply(shift_up, (v, 1)));
    assert_majority(b, a, d, c, carry);
    result
}

// Rotation by a compile-time distance is an affine permutation.
fn ror(b: &mut Builder<impl Config>, x: Wire, n: usize) -> Wire {
    let (lo, hi) = b.apply(split, (x, n));
    b.apply(join, (hi, lo))
}

macro_rules! addresses {
    ($($v:ident = $a:literal => $($handler:ident)::+),+ $(,)?) => {
        #[repr(u16)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Precompile { $($v = $a),+ }
        impl Precompile {
            pub const ALL: [Self;18] = [$(Self::$v),+];

            /// Resolve the same handler symbol in a standalone program or a full EVM.
            pub const fn handler(self) -> &'static str {
                match self { $(Self::$v => $($handler)::+::ID),+ }
            }
        }
    };
}
addresses! {
    EcRecover = 1 => signature::ecrecover,
    Sha256 = 2 => digest::sha256,
    Ripemd160 = 3 => digest::ripemd160,
    Identity = 4 => identity,
    ModExp = 5 => modexp::modexp,
    Bn254Add = 6 => bn254::ecadd,
    Bn254Mul = 7 => bn254::ecmul,
    Bn254Pairing = 8 => pairing::bn_pairing,
    Blake2F = 9 => blake2::blake2f,
    PointEvaluation = 10 => pairing::kzg::evaluate,
    BlsG1Add = 11 => bls::g1add,
    BlsG1Msm = 12 => bls::g1msm,
    BlsG2Add = 13 => bls::g2add,
    BlsG2Msm = 14 => bls::g2msm,
    BlsPairing = 15 => pairing::bls_pairing,
    BlsMapFpToG1 = 16 => bls::map::map_fp,
    BlsMapFp2ToG2 = 17 => bls::map::map_fp2,
    P256Verify = 0x100 => signature::p256verify,
}

rcs::dsl::build::component_registry!(pub PRECOMPILES: [
    identity,input_block,...modexp::MODEXP,...bls::BLS,...pairing::PAIRING,
    pairing::kzg::evaluate,pairing::kzg::decompress,pairing::kzg::verify,
    ...digest::DIGESTS,...blake2::BLAKE2,...curve::CURVES,
    bn254::ecadd,bn254::ecmul,...signature::SIGNATURES
]);

impl Precompile {
    /// Both membership and target use the same mutually exclusive equalities.
    /// Compare the shared high bits once. Each runner ID must be a constant.
    pub fn route<C: Config>(
        b: &mut Builder<C>,
        address: Wire,
        mut id: impl FnMut(&mut Builder<C>, Self) -> Wire,
    ) -> (Wire, Wire) {
        let (lo, hi) = b.apply(split, (width(address, 160), 9));
        let small = crate::bytes::is_zero(b, hi);
        let mut hit = zero(b, 1);
        let mut target = zero(b, 64);
        for which in Self::ALL {
            let key = b.constant(9, &[which as u64]);
            let matches = same(b, lo, key);
            let yes = b.and(small, matches);
            let handler = width(id(b, which), 64);
            hit = b.apply(xor, (hit, yes));
            target = select(b, yes, handler, target);
        }
        (hit, target)
    }

    pub fn dispatch<C: OpcodeRunner>(b: &mut Builder<C>, address: Wire) -> (Wire, Wire) {
        Self::route(b, address, C::precompile_id)
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// Reserve the complete result in the fresh no-fetch child. The handler
    /// pays its own gas, writes raw words with Ram::store and exits with this
    /// range. Only the parent's requested prefix is copied by the continuation.
    pub fn precompile_output(&mut self, length: Wire) -> MemoryRange {
        let b = &mut *self.b;
        let blank = zero(b, 32);
        equal(b, self.hot.code, blank);
        let empty = zero(b, 21);
        equal(b, self.hot.words, empty);
        let bias = b.constant(26, &[31]);
        let rounded = checked_add(b, width(length, 26), bias);
        self.hot.words = b.apply(split, (rounded, 5)).1;
        let base = zero(b, 26);
        self.paid_range(base, length)
    }
}

// Keep calldata alignment and virtual padding in one helper. Otherwise
// every possible number of backing RAM words duplicates the rest of each
// caller, including all of its gas, validity and return paths.
#[component(wtns_inputs=[64,64,59,26,64,40])]
pub fn input_block<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let hot = std::array::from_fn(|i| b.wtns_input(i));
    let offset = b.apply(zero_ext_high, (b.wtns_input(3), 256));
    let mut call = Clocked::receive(b);
    let mut words = None;
    call.with_memory(hot, |ctx| {
        words = Some(ctx.calldata().load_words_padded::<4>(offset))
    });
    call.reply(words.unwrap());
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    fn input_words<const N: usize>(&mut self) -> [Wire; N] {
        let start = zero(self.b, 26);
        self.input_at(start)
    }

    fn input_at<const N: usize>(&mut self, offset: Wire) -> [Wire; N] {
        let [_, a, c, d] = self.hot.pack(self.b);
        let mut result = [a; N];
        for (i, chunk) in result.chunks_mut(4).enumerate() {
            let start = if i == 0 {
                offset
            } else {
                let delta = self.b.constant(26, &[128 * i as u64]);
                checked_add(self.b, offset, delta)
            };
            let block = self.call_clocked(id!(input_block), &[a, c, d, start], [256; 4]);
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        result
    }

    fn finish_words<const N: usize>(mut self, words: [Wire; N]) {
        let len = self.b.constant(26, &[(32 * N) as u64]);
        let output = self.precompile_output(len);
        for (i, v) in words.into_iter().enumerate() {
            let index = self.b.constant(21, &[i as u64]);
            self.store(index, v);
        }
        C::exit(self, Outcome::Success, Some(output));
    }

    // These fees depend only on the input length. No memory or output
    // access precedes the charge. Parent RAM and transaction data fit in
    // 26 bits under the Osaka gas limits.
    fn priced_input(&mut self, base: u64, per_word: u32) -> Option<Wire> {
        let fee = self.b.constant(32, &[base]);
        if !self.try_charge(fee) {
            return None;
        }
        let len = self.calldata().byte_len();
        if !self.try_charge_words(len, per_word) {
            return None;
        }
        Some(narrow(self.b, len, 26))
    }
}

#[component(wtns_inputs = HOT_WIDTHS)]
pub fn identity<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    let mut ctx = Context::receive(b);
    if let Some(len) = ctx.priced_input(15, 3) {
        let output = ctx.precompile_output(len);
        ctx.calldata().copy_whole(&output);
        C::exit(ctx, Outcome::Success, Some(output));
    } else {
        C::exit(ctx, Outcome::Fault, None);
    }
    b.wtns_return([]);
}
