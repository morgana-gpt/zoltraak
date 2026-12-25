//! Check the subtraction and sign relations in isolation. The products are
//! ordinary test inputs. Binding them to the quotient is the multiplier's job.
use rcs::dsl::build::{BuiltProgram, Program};
use ruint::aliases::{U256, U512};

const ZERO: U256 = U256::ZERO;
const ONE: U256 = U256::ONE;
const MAX: U256 = U256::MAX;

fn program() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

fn check<const N: usize>(p: &BuiltProgram, id: usize, args: [U256; 5], want: Option<&[U256]>) {
    let inputs = args.map(U256::into_limbs);
    let (records, out) = witness::wg1_at::<N>(&mut (), id, inputs.as_flattened());
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let i = witness::component_index(id);
    let c = &p.components[i];
    let range = &result.components[i];
    let w = &result.images.witness[range.base.witness..][..range.stride.witness];
    assert_eq!(c.satisfies(w), want.is_some(), "id {id}, {args:x?}");
    if let Some(want) = want {
        let expected = want.iter().map(|x| x.into_limbs()).collect::<Vec<_>>();
        assert_eq!(out.as_slice(), expected.as_flattened());
        assert!(
            c.evaluate_outputs(w)
                .into_iter()
                .eq(expected.into_iter().map(|x| Some(x.to_vec())))
        );
    }
}

fn halves(n: U512) -> [U256; 2] {
    [
        U256::from_limbs_slice(&n.as_limbs()[..4]),
        U256::from_limbs_slice(&n.as_limbs()[4..]),
    ]
}

#[test]
fn word_carry_and_two_word_reductions() {
    let p = program();
    let wide = witness::id!(program::residual);
    let sum = witness::id!(program::sum_residual);
    let top = ONE << 255_usize;
    for d in [U256::from(2), U256::from(3), top - ONE, top, top + ONE, MAX] {
        let m = U512::from(d);
        for x in [ZERO, ONE, top, MAX] {
            for y in [ZERO, ONE, top, MAX] {
                let (xw, yw) = (U512::from(x), U512::from(y));
                // The carried sum and full product must be reduced before narrowing.
                let total = xw + yw;
                let (q, r) = total.div_rem(m);
                assert_eq!(halves(q)[1], ZERO);
                let [lo, hi] = halves(total - r);
                check::<4>(&p, sum, [x, y, d, lo, hi], Some(&[halves(r)[0]]));

                let product = xw * yw;
                let [low, high] = halves(product);
                let reduced = high % d;
                check::<4>(
                    &p,
                    wide,
                    [high, ZERO, d, high - reduced, ZERO],
                    Some(&[reduced]),
                );
                let next = (U512::from(reduced) << 256_usize) | U512::from(low);
                let rem = product % m;
                assert_eq!(halves(next / m)[1], ZERO);
                let [lo, hi] = halves(next - rem);
                check::<4>(&p, wide, [low, reduced, d, lo, hi], Some(&[halves(rem)[0]]));
            }
        }
    }
}

#[test]
fn signs_minimum_and_truncation_toward_zero() {
    let p = program();
    let id = witness::id!(program::signed_parts);
    let min = ONE << 255_usize;
    let abs = |x: U256| if x.bit(255) { x.wrapping_neg() } else { x };
    let values = [
        ZERO,
        ONE,
        U256::from(7),
        min - ONE,
        min,
        min + ONE,
        MAX - ONE,
        MAX,
    ];
    for x in values {
        for y in values {
            let (a, d) = (abs(x), abs(y));
            if d == ZERO {
                // The opcode must select its separate zero-result path.
                check::<16>(&p, id, [x, y, ZERO, ZERO, ZERO], None);
                continue;
            }
            let (q, r) = a.div_rem(d);
            let sq = if x.bit(255) != y.bit(255) {
                q.wrapping_neg()
            } else {
                q
            };
            let sr = if x.bit(255) { r.wrapping_neg() } else { r };
            check::<16>(&p, id, [x, y, q, a - r, ZERO], Some(&[a, d, sq, sr]));
        }
    }
}

#[test]
fn malformed_differences_cannot_hide_in_discarded_bits() {
    let p = program();
    for id in [
        witness::id!(program::residual),
        witness::id!(program::sum_residual),
    ] {
        for inputs in [
            [ZERO, ZERO, ZERO, ZERO, ZERO],       // no remainder below zero
            [ONE, ZERO, ONE, ZERO, ZERO],         // equal to divisor
            [ZERO, ZERO, MAX, MAX, MAX],          // subtraction wrapping to one
            [ONE, ZERO, MAX, ONE, ONE],           // excess high word
            [ONE, ZERO, MAX, ONE, U256::from(2)], // above a 257-bit sum
        ] {
            check::<4>(&p, id, inputs, None);
        }
    }
    let wide = witness::id!(program::residual);
    check::<4>(&p, wide, [ZERO, ONE, MAX, ZERO, ZERO], None);
    // At high == d the short MULMOD route cannot work. Even with the
    // largest representable quotient, (2^256 - 1) × d leaves r == d.
    for d in [U256::from(2), ONE << 255_usize, MAX] {
        check::<4>(&p, wide, [ZERO, d, d, d.wrapping_neg(), d - ONE], None);
    }
    // A real borrow out of the low half is allowed.
    check::<4>(&p, wide, [ZERO, ONE, MAX, MAX, ZERO], Some(&[ONE]));
    let signed = witness::id!(program::signed_parts);
    check::<16>(&p, signed, [ONE, ONE, ONE, ONE, ONE], None);
}
