//! Fixed-width forms of the ordinary builder operations. Only the Rust
//! handles change. The underlying helpers own the circuit construction.
use super::*;

impl<C: Config> Builder<'_, C> {
    /// An unsigned literal, zero-extended to N bits. Rejects values that do
    /// not fit, just like a multi-limb constant.
    pub fn literal<const N: usize>(&mut self, value: u64) -> AffineU<N> {
        const { assert!(N > 0 && N <= uint::MAX_BITS) }
        let raw = self.constant_u64(N, value);
        self.typed(raw)
    }

    pub(crate) fn constant_u64(&mut self, bits: usize, value: u64) -> AffineUN {
        if bits <= 64 {
            self.constant(bits, &[value])
        } else {
            let mut words = vec![0; bits.div_ceil(64)];
            words[0] = value;
            self.constant(bits, &words)
        }
    }
}

impl<const N: usize> AffineU<N> {
    /// Constrain the sum to fit in N bits.
    ///
    /// ```compile_fail
    /// use rcs::dsl::build::{AffineU, Builder, Config};
    /// fn add(b: &mut Builder<impl Config>, x: AffineU<32>, y: AffineU<16>) {
    ///     x.checked_add(b, y);
    /// }
    /// ```
    pub fn checked_add(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        Self(helpers::checked_add(b, self.0, rhs.0))
    }

    /// Advance an unsigned counter without wraparound.
    pub fn checked_increment(self, b: &mut Builder<impl Config>) -> Self {
        Self(helpers::checked_increment(b, self.0))
    }

    /// Constrain the unsigned value to be strictly less than the limit.
    pub fn assert_lt(self, b: &mut Builder<impl Config>, limit: Self) {
        helpers::assert_lt(b, self.0, limit.0);
    }

    /// Constrain the unsigned value to be at most the limit.
    pub fn assert_le(self, b: &mut Builder<impl Config>, limit: Self) {
        helpers::assert_le(b, self.0, limit.0);
    }

    /// Constrain the difference to be nonnegative.
    pub fn checked_sub(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        Self(helpers::checked_sub(b, self.0, rhs.0))
    }

    /// Return the sum modulo 2^N and the carry.
    pub fn overflowing_add(self, b: &mut Builder<impl Config>, rhs: Self) -> (Self, AffineU<1>) {
        let (sum, carry) = helpers::overflowing_add(b, self.0, rhs.0);
        (Self(sum), AffineU(carry))
    }

    /// Return the difference modulo 2^N and the borrow.
    pub fn overflowing_sub(self, b: &mut Builder<impl Config>, rhs: Self) -> (Self, AffineU<1>) {
        let (diff, borrow) = helpers::overflowing_sub(b, self.0, rhs.0);
        (Self(diff), AffineU(borrow))
    }

    pub fn unsigned_max(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        let (_, less) = self.overflowing_sub(b, rhs);
        less.select(b, rhs, self)
    }

    pub fn unsigned_min(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        let (_, less) = self.overflowing_sub(b, rhs);
        less.select(b, self, rhs)
    }

    /// Full unsigned product. OUT must be twice the width of either input.
    pub fn full_mul<const OUT: usize>(
        self,
        b: &mut Builder<impl Config>,
        rhs: Self,
    ) -> AffineU<OUT> {
        const { assert!(OUT == 2 * N) }
        AffineU(helpers::mul(b, self.0, rhs.0))
    }

    pub fn and(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        Self(b.and(self.0, rhs.0))
    }

    pub fn xor(self, b: &mut Builder<impl Config>, rhs: Self) -> Self {
        Self(b.apply(primitives::xor, (self.0, rhs.0)))
    }

    pub fn not(self, b: &mut Builder<impl Config>) -> Self {
        Self(b.apply(primitives::not, self.0))
    }

    pub fn shift_up(self, b: &mut Builder<impl Config>, bits: usize) -> Self {
        Self(b.apply(primitives::shift_up, (self.0, bits)))
    }

    pub fn shift_down(self, b: &mut Builder<impl Config>, bits: usize) -> Self {
        Self(b.apply(primitives::shift_down, (self.0, bits)))
    }

    pub fn equals(self, b: &mut Builder<impl Config>, rhs: Self) -> AffineU<1> {
        AffineU(helpers::equals(b, self.0, rhs.0))
    }

    pub fn is_zero(self, b: &mut Builder<impl Config>) -> AffineU<1> {
        AffineU(helpers::is_zero(b, self.0))
    }

    pub fn assert_equal(self, b: &mut Builder<impl Config>, rhs: Self) {
        helpers::assert_equal(b, self.0, rhs.0);
    }

    /// Keep the low bits and constrain all discarded bits to zero.
    pub fn checked_narrow<const M: usize>(self, b: &mut Builder<impl Config>) -> AffineU<M> {
        const { assert!(M > 0 && M <= N) }
        AffineU(helpers::checked_narrow(b, self.0, M))
    }

    /// Keep only the low bits, without constraining the discarded bits.
    pub fn low<const M: usize>(self, b: &mut Builder<impl Config>) -> AffineU<M> {
        const { assert!(M > 0 && M < N) }
        AffineU(b.apply(primitives::split, (self.0, M)).0)
    }

    /// Split into low and high parts, in that order.
    pub fn split<const LO: usize, const HI: usize>(
        self,
        b: &mut Builder<impl Config>,
    ) -> (AffineU<LO>, AffineU<HI>) {
        const { assert!(LO > 0 && HI > 0 && LO + HI == N) }
        let (lo, hi) = b.apply(primitives::split, (self.0, LO));
        (AffineU(lo), AffineU(hi))
    }

    /// Append the high part above this low part.
    pub fn join<const HI: usize, const OUT: usize>(
        self,
        b: &mut Builder<impl Config>,
        high: AffineU<HI>,
    ) -> AffineU<OUT> {
        const { assert!(OUT == N + HI) }
        AffineU(b.apply(primitives::join, (self.0, high.0)))
    }

    pub fn zero_extend<const M: usize>(self, b: &mut Builder<impl Config>) -> AffineU<M> {
        const { assert!(M >= N) }
        AffineU(b.apply(primitives::zero_ext_high, (self.0, M)))
    }

    /// Widen by appending M - N zero bits at the low end.
    pub fn pad_low<const M: usize>(self, b: &mut Builder<impl Config>) -> AffineU<M> {
        const { assert!(M >= N) }
        AffineU(b.apply(primitives::zero_ext_low, (self.0, M)))
    }

    pub fn sign_extend<const M: usize>(self, b: &mut Builder<impl Config>) -> AffineU<M> {
        const { assert!(M >= N) }
        AffineU(b.apply(primitives::sign_ext_high, (self.0, M)))
    }
}

impl AffineU<1> {
    /// Choose a component path and constrain this bit to the chosen edge.
    #[track_caller]
    pub fn branch(self, b: &mut Builder<impl Config>) -> bool {
        b.branch(self.0)
    }

    pub fn select<const N: usize>(
        self,
        b: &mut Builder<impl Config>,
        yes: AffineU<N>,
        no: AffineU<N>,
    ) -> AffineU<N> {
        AffineU(helpers::select(b, self.0, yes.0, no.0))
    }

    pub fn require(self, b: &mut Builder<impl Config>) {
        helpers::require(b, self.0);
    }
}
