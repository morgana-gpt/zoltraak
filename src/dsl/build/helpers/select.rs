//! Selection by a single bit. Only this module chooses the product strategy.
use super::super::{primitives::xor, *};

/// Select a precomputed XOR difference. The barrel shifter can use a count
/// bit directly and check its final advised difference without another witness.
pub(super) fn masked<C: Config>(
    b: &mut Builder<C>,
    flags: AffineUN,
    bit: usize,
    delta: AffineUN,
    expected: Option<AffineUN>,
) -> AffineUN {
    let mask = b.apply(super::broadcast, (flags, bit, delta.bits()));
    b.product(false, mask, delta, expected)
}

fn check<C: Config>(b: &Builder<C>, flag: AffineUN, x: AffineUN, y: AffineUN) {
    b.validate(flag);
    assert_eq!(flag.bits(), 1, "selection requires a single bit");
    b.equal(x, y);
}

/// Return `yes` when `flag` is one and `no` otherwise. Both arms have the same width.
pub fn select<C: Config>(
    b: &mut Builder<C>,
    flag: AffineUN,
    yes: AffineUN,
    no: AffineUN,
) -> AffineUN {
    check(b, flag, yes, no);
    if yes == no {
        return yes;
    }
    let f = b.data.expression(flag);
    if f.terms.is_empty() {
        return if f.constant.first() == Some(&1) {
            yes
        } else {
            no
        };
    }

    // Two literal tags differ by a constant mask. Copy the flag only to
    // differing bits, so selecting component IDs needs no Boolean row.
    let (t, f) = (b.data.expression(yes), b.data.expression(no));
    if t.terms.is_empty() && f.terms.is_empty() {
        let mut bits = Vec::new();
        for i in 0..yes.bits().div_ceil(64) {
            let mut mask =
                t.constant.get(i).copied().unwrap_or(0) ^ f.constant.get(i).copied().unwrap_or(0);
            while mask != 0 {
                bits.push((flag, 0, i * 64 + mask.trailing_zeros() as usize, 1));
                mask &= mask - 1;
            }
        }
        return b.wire_sum(yes.bits(), f.constant.clone(), bits);
    }
    let diff = b.apply(xor, (yes, no));
    let change = masked(b, flag, 0, diff, None);
    b.apply(xor, (no, change))
}

/// Swap two equal-width words if the flag is one. Both outputs share one product.
pub fn conditional_swap<C: Config>(
    b: &mut Builder<C>,
    flag: AffineUN,
    x: AffineUN,
    y: AffineUN,
) -> (AffineUN, AffineUN) {
    check(b, flag, x, y);
    let diff = b.apply(xor, (x, y));
    let change = masked(b, flag, 0, diff, None);
    (b.apply(xor, (x, change)), b.apply(xor, (y, change)))
}

/// Walk both encoded tuples from the low end. Split at lane boundaries
/// so shared fields stay free and only a missing high suffix becomes zero.
pub(in crate::dsl::build) fn select_tuple<C: Config>(
    b: &mut Builder<C>,
    flag: AffineUN,
    yes: Vec<AffineUN>,
    no: Vec<AffineUN>,
) -> Vec<AffineUN> {
    let mut sides = [yes, no].map(|tuple| (tuple.into_iter().peekable(), 0));
    let mut out = Vec::new();
    while let Some(n) = sides
        .iter_mut()
        .filter_map(|(s, offset)| s.peek().map(|v| v.bits() - *offset))
        .min()
    {
        let [x, y] = sides.each_mut().map(|(s, offset)| {
            let Some(&v) = s.peek() else {
                return b.constant(n, &vec![0; n.div_ceil(64)]);
            };
            let start = *offset;
            *offset += n;
            if *offset == v.bits() {
                s.next();
                *offset = 0;
            }
            if n == v.bits() {
                v
            } else {
                b.wire_sum(n, vec![], [(v, start, 0, n)])
            }
        });
        out.push(select(b, flag, x, y));
    }
    out
}
