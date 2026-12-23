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

#[cfg(any(feature = "recursion", feature = "xmss-root"))]
use super::{AffineTerm, AffineUN, Builder, Config, Expression};

#[cfg(any(feature = "recursion", feature = "xmss-root"))]
impl<C: Config> Builder<'_, C> {
    /// A new private input, allocated when an application supplies an
    /// interleaved stream of advice and child results.
    pub(crate) fn private_input(&mut self, width: usize) -> AffineUN {
        let x = self.private(width);
        self.data.ir.inputs.push(x);
        self.to_wtns(x)
    }

    /// XOR slices into a constant. Every source is a previously built affine
    /// expression. Clipping preserves the original witness and helper sources.
    pub(crate) fn wire_sum(
        &mut self,
        width: usize,
        mut constant: Vec<u64>,
        parts: impl IntoIterator<Item = (AffineUN, usize, usize, usize)>,
    ) -> AffineUN {
        super::check_width(width);
        constant.resize(width.div_ceil(64), 0);
        let mut terms = Vec::new();
        for (x, src, dst, len) in parts {
            self.validate(x);
            assert!(src + len <= x.bits() && dst + len <= width);
            let e = self.data.ir.exprs[x.id].as_ref().unwrap();
            chunks(src, dst, len, |a, b, m| {
                constant[b / 64] ^=
                    ((e.constant.get(a / 64).copied().unwrap_or(0) >> (a % 64)) & m) << (b % 64);
            });
            for t in &e.terms {
                let first = src.max(t.dst_offset);
                let end = (src + len).min(t.dst_offset + t.length);
                if first < end {
                    terms.push(AffineTerm {
                        source: t.source,
                        src_offset: t.src_offset + (first - t.dst_offset),
                        dst_offset: dst + (first - src),
                        length: end - first,
                    });
                }
            }
        }
        if constant.iter().all(|&v| v == 0) {
            constant.clear();
        }
        self.push(width, |_| Expression {
            bits: width,
            constant,
            terms,
        })
    }
}
