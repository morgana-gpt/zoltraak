//! Width-polymorphic wiring helpers. Compose ranges at build time so that
//! even non-native widths need no operation-specific nodes or kernel code.
use super::*;

/// Split a run where either the source or destination crosses a limb.
pub(super) fn chunks(
    mut src: usize,
    mut dst: usize,
    mut len: usize,
    mut visit: impl FnMut(usize, usize, u64),
) {
    while len > 0 {
        let count = len.min(64 - src % 64).min(64 - dst % 64);
        visit(src, dst, u64::MAX >> (64 - count));
        src += count;
        dst += count;
        len -= count;
    }
}

// Resolve a native specialization at build time. Operations involving two
// widths are named by the wider one. Other widths use direct range wiring.
macro_rules! native {
    ($n:expr, $op:ident, $b:expr, $args:expr, $fallback:expr $(,$param:expr)?) => {{
        use super::primitives::*;
        match $n {
            3 => bits8::$op::apply($b,$args $(,$param)?)[0],
            4 => bits16::$op::apply($b,$args $(,$param)?)[0],
            5 => bits32::$op::apply($b,$args $(,$param)?)[0],
            6 => bits64::$op::apply($b,$args $(,$param)?)[0],
            7 => bits128::$op::apply($b,$args $(,$param)?)[0],
            _ => $fallback,
        }
    }};
}
macro_rules! halves {
    ($n:expr, $op:ident, $b:expr, $args:expr, $fallback:expr) => {{
        use super::primitives::*;
        match $n {
            4 => bits16::$op::apply($b, $args),
            5 => bits32::$op::apply($b, $args),
            6 => bits64::$op::apply($b, $args),
            7 => bits128::$op::apply($b, $args),
            _ => $fallback,
        }
    }};
}

impl Builder {
    /// Start with a constant fill and XOR in slices of existing expressions.
    fn wire(
        &mut self,
        n: usize,
        ones: bool,
        parts: &[(AffineUN, usize, usize, usize)],
    ) -> AffineUN {
        let bits = width(n);
        let mut constant = Vec::new();
        let mut terms = Vec::new();
        for &(x, src, dst, len) in parts {
            self.validate(x);
            assert!(len <= width(x.n) && src <= width(x.n) - len);
            assert!(len <= bits && dst <= bits - len);
            let expr = &self.data.ir.exprs[x.id];
            if !expr.constant.is_empty() && len > 0 {
                constant.resize(bits.div_ceil(64), 0u64);
                chunks(src, dst, len, |s, d, mask| {
                    constant[d / 64] ^= ((expr.constant[s / 64] >> (s % 64)) & mask) << (d % 64);
                });
            }
            for term in &expr.terms {
                let start = src.max(term.dst_offset);
                let end = (src + len).min(term.dst_offset + term.length);
                if start < end {
                    terms.push(AffineTerm {
                        source: term.source,
                        src_offset: term.src_offset + (start - term.dst_offset),
                        dst_offset: dst + (start - src),
                        length: end - start,
                    });
                }
            }
        }
        if ones {
            constant.resize(bits.div_ceil(64), 0);
            for word in &mut constant {
                *word = !*word;
            }
            if bits < 64 {
                constant[0] &= (1 << bits) - 1;
            }
        }
        self.push(Expression { n, constant, terms })
    }
    pub fn split(&mut self, x: AffineUN) -> (AffineUN, AffineUN) {
        let n = x.n.checked_sub(1).expect("cannot split a bit");
        let len = width(n);
        let [lo, hi] = halves!(
            x.n,
            split,
            self,
            [x],
            [
                self.wire(n, false, &[(x, 0, 0, len)]),
                self.wire(n, false, &[(x, len, 0, len)]),
            ]
        );
        (lo, hi)
    }
    pub fn join(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.equal(x, y);
        let len = width(x.n);
        halves!(
            x.n + 1,
            join,
            self,
            [x, y],
            [self.wire(x.n + 1, false, &[(x, 0, 0, len), (y, 0, len, len)])]
        )[0]
    }
    pub fn zero_ext_low(&mut self, x: AffineUN, to: usize) -> AffineUN {
        assert!(to >= x.n);
        if x.n + 1 == to {
            return halves!(
                to,
                zero_ext_low,
                self,
                [x],
                [self.wire(to, false, &[(x, 0, width(x.n), width(x.n))])]
            )[0];
        }
        self.wire(to, false, &[(x, 0, width(to) - width(x.n), width(x.n))])
    }
    pub fn zero_ext_high(&mut self, x: AffineUN, to: usize) -> AffineUN {
        assert!(to >= x.n);
        if x.n + 1 == to {
            return halves!(
                to,
                zero_ext_high,
                self,
                [x],
                [self.wire(to, false, &[(x, 0, 0, width(x.n))])]
            )[0];
        }
        self.wire(to, false, &[(x, 0, 0, width(x.n))])
    }
    pub fn shift_up(&mut self, x: AffineUN, k: usize) -> AffineUN {
        let bits = width(x.n);
        native!(
            x.n,
            shift_up,
            self,
            [x],
            self.wire(x.n, false, &[(x, 0, k.min(bits), bits.saturating_sub(k))]),
            k
        )
    }
    pub fn shift_down(&mut self, x: AffineUN, k: usize) -> AffineUN {
        let bits = width(x.n);
        native!(
            x.n,
            shift_down,
            self,
            [x],
            self.wire(x.n, false, &[(x, k.min(bits), 0, bits.saturating_sub(k))]),
            k
        )
    }
    pub fn xor(&mut self, x: AffineUN, y: AffineUN) -> AffineUN {
        self.equal(x, y);
        if x == y {
            return self.wire(x.n, false, &[]);
        }
        native!(
            x.n,
            xor,
            self,
            [x, y],
            self.wire(x.n, false, &[(x, 0, 0, width(x.n)), (y, 0, 0, width(y.n))])
        )
    }
    pub fn not(&mut self, x: AffineUN) -> AffineUN {
        native!(
            x.n,
            not,
            self,
            [x],
            self.wire(x.n, true, &[(x, 0, 0, width(x.n))])
        )
    }
}
