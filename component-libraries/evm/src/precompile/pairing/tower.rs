//! Fp²[v]/(v³ - ξ), extended by w² = v. A packed Fp¹² value
//! stores the three coefficients of A, followed by the three of B,
//! for A + Bw. Each coefficient is canonical, including intermediate
//! values, so equality can be checked directly on the packed bits.
use super::*;

pub(super) struct Tower<'a, 'cfg, C: CallConvention> {
    pub b: &'a mut Builder<'cfg, C>,
    pub p: Wire,
    pub large: bool,
}

impl<'a, 'cfg, C: CallConvention> Tower<'a, 'cfg, C> {
    pub fn new(b: &'a mut Builder<'cfg, C>, large: bool) -> Self {
        let p = if large {
            b.constant(512, &bls::P)
        } else {
            b.constant(256, &bn254::MODULUS)
        };
        Self { b, p, large }
    }

    pub fn sum(&mut self, x: Wire, y: Wire) -> Wire {
        self.b
            .call_sync(op!(self.large, sum), &[x, y], [2 * self.p.bits()])[0]
    }
    pub fn diff(&mut self, x: Wire, y: Wire) -> Wire {
        self.b
            .call_sync(op!(self.large, diff), &[x, y], [2 * self.p.bits()])[0]
    }
    pub fn mul(&mut self, x: Wire, y: Wire) -> Wire {
        modular::times(self.b, x, y, self.p)
    }
    pub fn div(&mut self, n: Wire, d: Wire) -> Wire {
        modular::divide(self.b, n, d, self.p)
    }
    pub fn neg(&mut self, x: Wire) -> Wire {
        let z = zero(self.b, x.bits());
        self.diff(z, x)
    }
    fn xi(&mut self, x: Wire) -> Wire {
        let n = self.p.bits();
        let (a, b) = self.b.apply(split, (x, n));
        let z = zero(self.b, n);
        let neg_b = modular::minus(self.b, z, b, self.p);
        let ix = self.b.apply(join, (neg_b, a));
        let base = self.sum(x, ix);
        if self.large {
            return base;
        }
        let mut eight = x;
        for _ in 0..3 {
            eight = self.sum(eight, eight);
        }
        self.sum(base, eight)
    }
    pub fn frob_coefficient(&mut self, x: Wire, e: usize) -> Wire {
        let m = self.p.bits();
        let (re, im) = self.b.apply(split, (x, m));
        let z = zero(self.b, m);
        let im = modular::minus(self.b, z, im, self.p);
        let conj = self.b.apply(join, (re, im));
        if e == 0 {
            return conj;
        }
        let factor = if self.large {
            self.b.constant(1024, &constants::BLS_FROB[e])
        } else {
            self.b.constant(512, &constants::BN_FROB[e])
        };
        self.mul(conj, factor)
    }

    fn pair(&mut self, x: Wire) -> [Wire; 2] {
        let (a, b) = self.b.apply(split, (x, 6 * self.p.bits()));
        [a, b]
    }
    fn triple(&mut self, x: Wire) -> [Wire; 3] {
        let n = 2 * self.p.bits();
        let (a, bc) = self.b.apply(split, (x, n));
        let (b, c) = self.b.apply(split, (bc, n));
        [a, b, c]
    }
    fn combine(&mut self, x: Wire, y: Wire, subtract: bool) -> Wire {
        let a = self.triple(x);
        let b = self.triple(y);
        let c: [_; 3] = std::array::from_fn(|i| {
            if subtract {
                self.diff(a[i], b[i])
            } else {
                self.sum(a[i], b[i])
            }
        });
        join_words(self.b, &c)
    }
    fn by_v(&mut self, x: Wire) -> Wire {
        let [a, b, c] = self.triple(x);
        let hi = self.xi(c);
        join_words(self.b, &[hi, a, b])
    }
    pub fn product6(&mut self, x: Wire, y: Wire) -> Wire {
        let a = self.triple(x);
        let b = self.triple(y);
        let m: [_; 3] = std::array::from_fn(|i| self.mul(a[i], b[i]));
        let mut cross = |i: usize, j: usize| {
            let l = self.sum(a[i], a[j]);
            let r = self.sum(b[i], b[j]);
            let prod = self.mul(l, r);
            let diag = self.sum(m[i], m[j]);
            self.diff(prod, diag)
        };
        let [p, q, r] = [cross(1, 2), cross(0, 1), cross(0, 2)];
        let p = self.xi(p);
        let s = self.xi(m[2]);
        let out = [self.sum(m[0], p), self.sum(q, s), self.sum(r, m[1])];
        join_words(self.b, &out)
    }
    fn mul6(&mut self, x: Wire, y: Wire) -> Wire {
        self.b
            .call_sync(op!(self.large, product6), &[x, y], [6 * self.p.bits()])[0]
    }
    pub fn product12(&mut self, x: Wire, y: Wire) -> Wire {
        let [a, b] = self.pair(x);
        let [c, d] = self.pair(y);
        let ac = self.mul6(a, c);
        let bd = self.mul6(b, d);
        let vbd = self.by_v(bd);
        let real = self.combine(ac, vbd, false);
        let u = self.combine(a, b, false);
        let v = self.combine(c, d, false);
        let cross = self.mul6(u, v);
        let diag = self.combine(ac, bd, false);
        let imag = self.combine(cross, diag, true);
        self.b.apply(join, (real, imag))
    }
    pub fn mul12(&mut self, x: Wire, y: Wire) -> Wire {
        self.b
            .call_sync(op!(self.large, product12), &[x, y], [12 * self.p.bits()])[0]
    }
    fn inv6(&mut self, x: Wire) -> Wire {
        let [a, b, c] = self.triple(x);
        let aa = self.mul(a, a);
        let bc = self.mul(b, c);
        let bc = self.xi(bc);
        let u = self.diff(aa, bc);
        let cc = self.mul(c, c);
        let cc = self.xi(cc);
        let ab = self.mul(a, b);
        let v = self.diff(cc, ab);
        let bb = self.mul(b, b);
        let ac = self.mul(a, c);
        let w = self.diff(bb, ac);
        let au = self.mul(a, u);
        let cv = self.mul(c, v);
        let bw = self.mul(b, w);
        let cross = self.sum(cv, bw);
        let cross = self.xi(cross);
        let den = self.sum(au, cross);
        let unit = one(self.b, 2 * self.p.bits());
        let scale = self.div(unit, den);
        let out = [u, v, w].map(|t| self.mul(t, scale));
        join_words(self.b, &out)
    }
    pub fn inverse(&mut self, x: Wire) -> Wire {
        let [a, b] = self.pair(x);
        let aa = self.mul6(a, a);
        let bb = self.mul6(b, b);
        let vbb = self.by_v(bb);
        let norm = self.combine(aa, vbb, true);
        let inv = self.inv6(norm);
        let u = self.mul6(a, inv);
        let v = self.mul6(b, inv);
        let z = zero(self.b, v.bits());
        let v = self.combine(z, v, true);
        self.b.apply(join, (u, v))
    }
    pub fn conjugate(&mut self, x: Wire) -> Wire {
        let [a, b] = self.pair(x);
        let z = zero(self.b, b.bits());
        let b = self.combine(z, b, true);
        self.b.apply(join, (a, b))
    }
    pub fn frobenius(&mut self, x: Wire) -> Wire {
        let [a, b] = self.pair(x);
        let [a, b] = [a, b].map(|x| self.triple(x));
        let out = [a, b]
            .into_iter()
            .flatten()
            .zip([0, 2, 4, 1, 3, 5])
            .map(|(x, e)| self.frob_coefficient(x, e))
            .collect::<Vec<_>>();
        join_words(self.b, &out)
    }
}
