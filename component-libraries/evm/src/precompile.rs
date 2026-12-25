//! Osaka's direct precompile addresses and runner-owned continuations.
//! Individual handlers supply their own gas and output constraints.
use crate::{Context, MemoryRange, OpcodeRunner, Wire, account::same, channels::*};
use rcs::dsl::build::{Builder, Config, helpers::*, primitives::*};

macro_rules! addresses {
    ($($v:ident = $a:literal),+ $(,)?) => {
        #[repr(u16)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Precompile { $($v = $a),+ }
        impl Precompile {
            pub const ALL: [Self;18] = [$(Self::$v),+];
        }
    };
}
addresses! {
    EcRecover=1,Sha256=2,Ripemd160=3,Identity=4,ModExp=5,
    Bn254Add=6,Bn254Mul=7,Bn254Pairing=8,Blake2F=9,PointEvaluation=10,
    BlsG1Add=11,BlsG1Msm=12,BlsG2Add=13,BlsG2Msm=14,BlsPairing=15,
    BlsMapFpToG1=16,BlsMapFp2ToG2=17,P256Verify=0x100
}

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
