//! Product-to-one check. Apply the easy exponent (p⁶ - 1)(p² + 1)
//! first, so conjugation is an inverse throughout the hard part.
use super::*;

pub(super) fn step(b: &mut Builder<impl CallConvention>, large: bool) {
    let [base, x, bits, n] = std::array::from_fn(|i| b.wtns_input(i));
    let mut t = Tower::new(b, large);
    let square = t.mul12(x, x);
    let bit = t.b.apply(broadcast, (bits, 63, 1));
    let x = if t.b.branch(bit) {
        t.mul12(square, base)
    } else {
        square
    };
    let [bits, left, again] = advance(b, bits, n);
    let next = [base, x, bits, left];
    TailOnly::receive(b).finish_loop(again, &next, (op!(large, power_done), &next), [x.bits()]);
}

pub(super) fn done(b: &mut Builder<impl CallConvention>, large: bool) {
    let x = b.wtns_input(1);
    let inv = Tower::new(b, large).conjugate(x);
    TailOnly::receive(b).reply([inv]);
}

struct Hard<'a, 'cfg, C: CallConvention> {
    call: Clocked<'a, 'cfg, C>,
    large: bool,
}
impl<C: CallConvention> Hard<'_, '_, C> {
    fn mul(&mut self, a: Wire, b: Wire) -> Wire {
        Tower::new(self.call.b, self.large).mul12(a, b)
    }
    fn conj(&mut self, x: Wire) -> Wire {
        self.call
            .b
            .call_sync(op!(self.large, conjugate), &[x], [x.bits()])[0]
    }
    fn frob(&mut self, mut x: Wire, n: usize) -> Wire {
        for _ in 0..n {
            x = self
                .call
                .b
                .call_sync(op!(self.large, frobenius), &[x], [x.bits()])[0];
        }
        x
    }
    fn neg_seed(&mut self, x: Wire) -> Wire {
        let seed = if self.large { BLS_SEED } else { BN_SEED };
        let [flags, n] = digits(self.call.b, seed as u128);
        self.call
            .call_tail_only(op!(self.large, power), &[x, x, flags, n], [x.bits()])[0]
    }

    // Hayashida, Hayasaka and Teruya (ePrint 2020/875).
    // For the negative BLS parameter x, the exponent is
    // 3 + (x-1)² (x+p) (x²+p²-1).
    fn bls(&mut self, r: Wire) -> Wire {
        let mut t = r;
        for _ in 0..2 {
            let power = self.neg_seed(t);
            let inverse = self.conj(t);
            t = self.mul(power, inverse);
        }
        let power = self.neg_seed(t);
        let frob = self.frob(t, 1);
        t = self.mul(power, frob);
        let power = self.neg_seed(t);
        let power = self.neg_seed(power);
        let frob = self.frob(t, 2);
        let inv = self.conj(t);
        let terms = self.mul(power, frob);
        let terms = self.mul(terms, inv);
        let square = self.mul(r, r);
        let cube = self.mul(r, square);
        self.mul(terms, cube)
    }

    // Fuentes-Castañeda, Knapp and Rodríguez-Henríquez. The four
    // coefficients below are combined in radix p. The resulting
    // exponent differs from the hard exponent by a factor coprime
    // to the prime subgroup order, preserving the identity test.
    fn bn(&mut self, r: Wire) -> Wire {
        let t = self.neg_seed(r);
        let minus_2x = self.mul(t, t);
        let minus_4x = self.mul(minus_2x, minus_2x);
        let minus_6x = self.mul(minus_4x, minus_2x);
        let six_x2 = self.neg_seed(minus_6x);
        let twelve_x2 = self.mul(six_x2, six_x2);
        let neg_cube = self.neg_seed(twelve_x2);
        let cube = self.conj(neg_cube);
        let six_x = self.conj(minus_6x);
        let common = self.mul(cube, six_x2);
        let c2 = self.mul(common, six_x);
        let c1 = self.mul(c2, minus_2x);
        let c0 = self.mul(c2, six_x2);
        let c0 = self.mul(c0, r);
        let inv = self.conj(r);
        let c3 = self.mul(c1, inv);
        let mut out = c3;
        for digit in [c2, c1, c0] {
            let shift = self.frob(out, 1);
            out = self.mul(shift, digit);
        }
        out
    }
}

pub(super) fn check(b: &mut Builder<impl CallConvention>, large: bool) {
    let f = b.wtns_input(0);
    let unit = one(b, f.bits());
    let trivial = equals(b, f, unit);
    if b.branch(trivial) {
        return Clocked::receive(b).reply([trivial]);
    }
    let [inverse] = b.call_sync(op!(large, inverse), &[f], [f.bits()]);
    let mut h = Hard {
        call: Clocked::receive(b),
        large,
    };
    let conj = h.conj(f);
    let a = h.mul(conj, inverse);
    let shifted = h.frob(a, 2);
    let r = h.mul(shifted, a);
    let result = if large { h.bls(r) } else { h.bn(r) };
    let ok = equals(h.call.b, result, unit);
    h.call.reply([ok]);
}
