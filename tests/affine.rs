//! Build first, then explicitly probe the selected native specializations.
use rcs::dsl::build::affine::BinaryDefinition;
use rcs::dsl::build::primitives::*;
use rcs::dsl::build::{AffineDefinition, AffineUN, BuiltComponent, U};
fn binary(c: &BuiltComponent, x: AffineUN) -> &BinaryDefinition {
    let Source::Application(id, _) = c.expression(x).terms[0].source else {
        panic!()
    };
    let AffineDefinition::Binary(d) = c.definitions()[c.applications()[id].definition].as_ref()
    else {
        panic!()
    };
    d
}
fn mix_probe(a: &[Vec<u64>]) -> Vec<Vec<u64>> {
    vec![vec![mix::native(a[0][0], a[1][0])]]
}
fn nested_probe(x: &[Vec<u64>]) -> Vec<Vec<u64>> {
    let w = x[3][0] as u128 | ((x[3][1] as u128) << 64);
    let ([a, b], (f, n)) = nested::native(([x[0][0] as u16, x[1][0] as u16], x[2][0] != 0), w);
    vec![
        vec![a as u64],
        vec![b as u64],
        vec![f as u64],
        vec![n as u64, (n >> 64) as u64],
    ]
}
fn u<const N: usize>(words: &[u64]) -> U<N>
where
    rcs::dsl::build::uint::Width<N>: rcs::dsl::build::uint::Storage,
{
    use rcs::dsl::build::uint::{Storage, Width};
    let mut w = Width::<N>::zero();
    w.as_mut().copy_from_slice(words);
    U::from_words(w)
}

use rcs::dsl::build::affine::{Argument, Shape};
use rcs::dsl::build::{AffineTerm, affine};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[affine]
fn mix(x: u64, y: u64) -> u64 {
    x ^ (y << 8)
}

#[test]
fn two_runs() {
    let mut b = Builder::new(&(), &[64, 64]);
    let args = (
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
    );
    let v = b.apply(mix, args);
    let c = b.finish();
    let d = binary(&c, v);
    d.extract(mix_probe).unwrap();
    assert_eq!(d.input_bits, [64, 64]);
    assert_eq!(d.outputs()[0].bits, 64);
    assert_eq!(d.outputs()[0].constant, [0]);
    assert_eq!(
        d.outputs()[0].terms,
        [
            AffineTerm {
                source: 0,
                src_offset: 0,
                dst_offset: 0,
                length: 64
            },
            AffineTerm {
                source: 1,
                src_offset: 0,
                dst_offset: 8,
                length: 56
            }
        ]
    );
    assert_eq!(c.evaluate(v, &[3, 5]), [mix::native(3, 5)]);
}

#[affine]
fn overlap(x: u8) -> u8 {
    !(x ^ ((x & 0b0110_1011) << 1))
}

#[test]
fn separated_runs_on_same_diagonal() {
    let mut b = Builder::new(&(), &[8]);
    let args = b.to_wtns(b.unconstr_input(0));
    let v = b.apply(overlap, args);
    let c = b.finish();
    let d = binary(&c, v);
    d.extract(|a| vec![vec![overlap::native(a[0][0] as u8) as u64]])
        .unwrap();
    assert_eq!(d.outputs()[0].constant, [255]);
    let runs: Vec<_> = d.outputs()[0]
        .terms
        .iter()
        .map(|t| (t.src_offset, t.dst_offset, t.length))
        .collect();
    assert_eq!(runs, [(0, 0, 8), (0, 1, 2), (3, 4, 1), (5, 6, 2)]);
    for x in 0..=255u8 {
        assert_eq!(c.evaluate(v, &[x.into()]), [overlap::native(x) as u64]);
    }
}

static PROBES: AtomicUsize = AtomicUsize::new(0);
#[affine]
fn rotate(#[constant] inverse: bool, x: u64, #[constant] k: u32) -> u64 {
    PROBES.fetch_add(1, Ordering::Relaxed);
    if inverse {
        x.rotate_right(k)
    } else {
        x.rotate_left(k)
    }
}

#[test]
fn specialize_once_per_function_and_constant_tuple() {
    let mut b = Builder::new(&(), &[64]);
    let x = b.to_wtns(b.unconstr_input(0));
    let v = b.apply(rotate, (false, x, 8));
    assert_eq!(b.apply(rotate, (false, x, 8)), v);
    let inv = b.apply(rotate, (true, x, 8));
    let other = b.apply(rotate, (false, x, 4));
    let c = b.finish();
    assert_eq!(PROBES.load(Ordering::Relaxed), 0);
    assert_eq!(c.definitions().len(), 3);
    for (handle, inverse, k) in [(v, false, 8), (inv, true, 8), (other, false, 4)] {
        binary(&c, handle)
            .extract(|x| vec![vec![rotate::native(inverse, x[0][0], k)]])
            .unwrap();
    }
    let a = binary(&c, v);
    let probes = PROBES.load(Ordering::Relaxed);
    assert!(probes > 65);
    a.extract(|_| panic!("already extracted")).unwrap();
    assert_eq!(c.evaluate(v, &[1]), [256]);
    assert_eq!(c.evaluate(inv, &[1]), [1 << 56]);
    assert_eq!(c.evaluate(other, &[1]), [16]);
    assert_eq!(a.native.path, concat!(module_path!(), "::rotate"));
    assert_eq!(
        a.native.arguments,
        [
            Argument::Constant {
                ty: "bool",
                value: "false".into()
            },
            Argument::Input(Shape::Scalar {
                ty: "u64",
                bits: 64
            }),
            Argument::Constant {
                ty: "u32",
                value: "8".into()
            }
        ]
    );
}

#[affine]
fn nested(input: ([u16; 2], bool), word: u128) -> ([u16; 2], (bool, u128)) {
    let ([a, b], flag) = input;
    ([a ^ b, b], (!flag, !word))
}

#[test]
fn heterogeneous_inputs_and_multiple_outputs() {
    let mut b = Builder::new(&(), &[16, 16, 1, 128]);
    let args = (
        (
            [
                b.to_wtns(b.unconstr_input(0)),
                b.to_wtns(b.unconstr_input(1)),
            ],
            b.to_wtns(b.unconstr_input(2)),
        ),
        b.to_wtns(b.unconstr_input(3)),
    );
    let (_, (_, v)) = b.apply(nested, args);
    let c = b.finish();
    let d = binary(&c, v);
    d.extract(nested_probe).unwrap();
    assert_eq!(d.input_bits, [16, 16, 1, 128]);
    assert_eq!(d.outputs()[3].terms[0].length, 128);
}

#[affine]
fn constant(#[constant] x: i8) -> i8 {
    x
}

#[test]
fn constant_without_wires() {
    let mut b = Builder::new(&(), &[]);
    let v = b.apply(constant, -2);
    let c = b.finish();
    let d = binary(&c, v);
    d.extract(|_| vec![vec![constant::native(-2) as u8 as u64]])
        .unwrap();
    assert_eq!(c.evaluate(v, &[]), [254]);
    assert!(d.outputs()[0].terms.is_empty());
}

#[affine]
fn nonlinear(x: u8, y: u8) -> (u8, u8) {
    (x ^ y, x & y)
}

#[test]
fn reject_bad_output_and_return_counterexample() {
    let mut b = Builder::new(&(), &[8, 8]);
    let args = (
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
    );
    let (v, _) = b.apply(nonlinear, args);
    let c = b.finish();
    for _ in 0..2 {
        let err = binary(&c, v)
            .extract(|a| {
                let (x, y) = nonlinear::native(a[0][0] as u8, a[1][0] as u8);
                vec![vec![x as u64], vec![y as u64]]
            })
            .unwrap_err();
        assert_eq!(err.output, 1);
        assert_eq!(err.inputs, [vec![255], vec![255]]);
        assert_eq!(err.native, [255]);
        assert_eq!(err.extracted, [0]);
    }
}

use rcs::dsl::build::{Builder, Image, Source, component, component_registry};

#[test]
fn shared_applications_feed_constraints_and_permutation_images() {
    let mut b = Builder::new(&(), &[64, 64]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let a = b.apply(mix, (x, y));
    let again = b.apply(mix, (x, y));
    let other = b.apply(mix, (y, x));
    assert_eq!(a, again);
    assert_ne!(a, other);
    let cancel = b.apply(mix, (a, y));
    let z = b.and(cancel, other);
    b.left(&[a, other, cancel, z]);
    b.unconstr_return([a, other, cancel, z]);
    let c = b.finish();
    binary(&c, a).extract(mix_probe).unwrap();
    assert_eq!(c.applications().len(), 3);
    assert_eq!(c.definitions().len(), 1);
    assert_eq!(c.witness.bits, 3 * 64);
    assert_eq!(
        c.expression(again).terms[0].source,
        Source::Application(0, 0)
    );
    let w = c.reference(&[&[5], &[12]]);
    let d = c.declaration();
    let expected = [
        mix::native(5, 12),
        mix::native(12, 5),
        5,
        5 & mix::native(12, 5),
    ];
    assert_eq!(c.evaluate_outputs(&w), expected.map(|v| Some(vec![v])));
    assert_eq!(d.evaluate(Image::Left, &w), expected);
    assert_eq!(d.evaluate(Image::Boolean(0), &w), [5]);
    assert_eq!(d.evaluate(Image::Boolean(1), &w), [mix::native(12, 5)]);
    assert_eq!(d.evaluate(Image::Boolean(2), &w), [expected[3]]);
    assert!(c.satisfies(&w));
}

#[test]
fn one_application_has_all_flattened_outputs() {
    let mut b = Builder::new(&(), &[16, 16, 1, 128]);
    let args = [
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
        b.to_wtns(b.unconstr_input(2)),
        b.to_wtns(b.unconstr_input(3)),
    ];
    let ([a, b1], (flag, n)) = b.apply(nested, (([args[0], args[1]], args[2]), args[3]));
    let results = [a, b1, flag, n];
    b.unconstr_return(results);
    b.right(&results);
    let c = b.finish();
    binary(&c, n).extract(nested_probe).unwrap();
    assert_eq!(c.witness.bits, 161);
    assert_eq!(c.applications().len(), 1);
    for (lane, &x) in results.iter().enumerate() {
        assert_eq!(
            c.expression(x).terms[0].source,
            Source::Application(0, lane)
        );
    }
    let w = c.reference(&[&[12], &[3], &[1], &[9, 1]]);
    let expected = [vec![15], vec![3], vec![0], vec![!9u64, !1u64]];
    assert_eq!(c.evaluate_outputs(&w), expected.clone().map(Some));
    let image = c.declaration().evaluate(Image::Right, &w);
    let side = &c.permutation[1];
    for (target, value) in side.tuples[0].iter().zip(expected) {
        assert_eq!(target.location.image, Image::Right);
        assert_eq!(side.layout.read(&image, target.location), value);
    }
}

#[test]
fn wiring_across_limbs_and_non_native_widths() {
    let mut b = Builder::new(&(), &[256, 4]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let shifted = b.apply(shift_up, (x, 69));
    let mask = b.constant(256, &[1, 2, 3, 4]);
    let z = b.apply(xor, (shifted, mask));
    let high = b.apply(shift_down, (z, 61));
    let bits = b.apply(not, y);
    let low = b.apply(zero_ext_low, (bits, 256));
    let result = b.apply(xor, (high, low));
    b.unconstr_return([result]);
    b.left(&[result]);
    let c = b.finish();
    binary(&c, shifted)
        .extract(|a| vec![shift_up::native::<256>(u(&a[0]), 69).words().to_vec()])
        .unwrap();
    binary(&c, z)
        .extract(|a| vec![xor::native::<256>(u(&a[0]), u(&a[1])).words().to_vec()])
        .unwrap();
    binary(&c, high)
        .extract(|a| vec![shift_down::native::<256>(u(&a[0]), 61).words().to_vec()])
        .unwrap();
    binary(&c, bits)
        .extract(|a| vec![not::native::<4>(u(&a[0])).words().to_vec()])
        .unwrap();
    binary(&c, low)
        .extract(|a| vec![zero_ext_low::native::<4, 256>(u(&a[0])).words().to_vec()])
        .unwrap();
    let w = c.reference(&[&[u64::MAX, 0, 1, 2], &[5]]);
    // Compute the same shifts independently using two 128-bit halves.
    let lo = u64::MAX as u128;
    let hi = 1u128 | (2u128 << 64);
    let z0 = (lo << 69) ^ (1 | (2u128 << 64));
    let z1 = ((hi << 69) | (lo >> 59)) ^ (3 | (4u128 << 64));
    let low = (z0 >> 61) | (z1 << 67);
    let high = (z1 >> 61) ^ (10u128 << 124);
    let expected = [
        low as u64,
        (low >> 64) as u64,
        high as u64,
        (high >> 64) as u64,
    ];
    assert_eq!(c.evaluate(result, &w), expected);
    assert_eq!(c.declaration().evaluate(Image::Left, &w), expected);
}

#[component(unconstr_inputs = [64,64])]
fn first(b: &mut Builder) {
    let args = [
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
    ];
    let z = b.apply(mix, (args[0], args[1]));
    b.unconstr_return([z]);
}
#[component(unconstr_inputs = [64,64])]
fn second(b: &mut Builder) {
    let args = [
        b.to_wtns(b.unconstr_input(1)),
        b.to_wtns(b.unconstr_input(0)),
    ];
    let z = b.apply(mix, (args[0], args[1]));
    b.unconstr_return([z]);
}
#[test]
fn sharing_is_scoped_to_one_program_build() {
    let registry = component_registry!(first, second,);
    let p = registry.target(first::ID).build(&()).unwrap();
    assert!(Arc::ptr_eq(
        &p.components[0].definitions()[0],
        &p.components[1].definitions()[0]
    ));
    let code = p.emit_wg1::<()>();
    assert_eq!(code.matches("kernel_affine__mix::apply_").count(), 2);
}

#[test]
fn installing_generated_terms_checks_the_layout_and_allows_a_corrected_input() {
    let registry = component_registry!(first, second,);
    let source = registry.target(first::ID).build(&()).unwrap();
    let kernel = source.binary_definitions()[0];
    kernel.extract(mix_probe).unwrap();
    let terms = serde_json::to_vec(&[kernel.outputs()]).unwrap();

    let built = registry.target(first::ID).build(&()).unwrap();
    assert!(built.install_extraction(b"[]").is_err());
    assert!(built.install_extraction(b"[[]]").is_err());
    built.install_extraction(&terms).unwrap();
    assert!(built.install_extraction(&terms).is_err());
}

#[test]
fn registry_order_does_not_rename_or_rewrite_independent_components() {
    let a = component_registry!(first, second,)
        .target(first::ID)
        .build(&())
        .unwrap();
    let b = component_registry!(second, first,)
        .target(first::ID)
        .build(&())
        .unwrap();
    for (left, right) in [
        (a.emit_wg1_crates::<()>(), b.emit_wg1_crates::<()>()),
        (a.emit_wg2_crates(), b.emit_wg2_crates()),
        (a.emit_kernel_crates(), b.emit_kernel_crates()),
    ] {
        assert!(!left.children.is_empty());
        assert!(left.children.keys().eq(right.children.keys()));
        for (key, unit) in left.children {
            assert_eq!(unit.source, right.children[&key].source, "{key}");
            assert_eq!(unit.kernels, right.children[&key].kernels);
        }
    }
}

#[test]
fn invalid_applications_fail_during_build() {
    for case in 0..4 {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[64, 16, 8]);
                let [x, y, z] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
                match case {
                    0 => {
                        b.apply(mix, (x, y));
                    }
                    1 => {
                        b.apply(zero_ext_low, (x, 32));
                    }
                    2 => {
                        let mut other = Builder::new(&(), &[64]);
                        let a = other.to_wtns(other.unconstr_input(0));
                        b.apply(mix, (x, a));
                    }
                    _ => {
                        b.apply(xor, (z, y));
                    }
                }
            })
            .is_err()
        );
    }
}

#[test]
fn extensions_and_cancellation() {
    let mut b = Builder::new(&(), &[64, 4]);
    let x = b.to_wtns(b.unconstr_input(0));
    let y = b.to_wtns(b.unconstr_input(1));
    let lo = b.apply(zero_ext_high, (x, 128));
    let hi = b.apply(zero_ext_low, (x, 128));
    let mut zero = y;
    for _ in 0..64 {
        zero = b.apply(xor, (zero, zero));
    }
    b.unconstr_return([lo, hi, zero]);
    let c = b.finish();
    binary(&c, lo)
        .extract(|a| vec![zero_ext_high::native::<64, 128>(u(&a[0])).words().to_vec()])
        .unwrap();
    binary(&c, hi)
        .extract(|a| vec![zero_ext_low::native::<64, 128>(u(&a[0])).words().to_vec()])
        .unwrap();
    binary(&c, zero)
        .extract(|a| vec![xor::native::<4>(u(&a[0]), u(&a[1])).words().to_vec()])
        .unwrap();
    let w = c.reference(&[&[42], &[5]]);
    assert_eq!(c.evaluate(lo, &w), [42, 0]);
    assert_eq!(c.evaluate(hi, &w), [0, 42]);
    assert_eq!(c.evaluate(zero, &w), [0]);
}

#[test]
fn field_scales_mix_both_limbs_before_slicing() {
    use rcs::E;
    use rcs::dsl::build::AffineDefinition;
    let mut b = Builder::new(&(), &[128, 128]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let k = E::new(0x123456789abcdef, 0xfedcba9876543210);
    assert_eq!(b.field_scale(x, E::new(1, 0)), x);
    let zero = b.field_scale(x, E::new(0, 0));
    let a = b.field_scale(x, k);
    assert_eq!(b.field_scale(x, k), a);
    let other = b.field_scale(y, k);
    let sum = b.apply(xor, (a, other));
    let offset = b.constant(128, &[0x88, 0x55]);
    let shifted = b.apply(xor, (sum, offset));
    let scaled = b.field_scale(shifted, k);
    let (lo, hi) = b.apply(split, (scaled, 64));
    let z = b.field_mul(scaled, y);
    b.left(&[hi, lo]);
    b.right(&[lo, hi]);
    let c = b.finish();
    binary(&c, sum)
        .extract(|a| vec![xor::native::<128>(u(&a[0]), u(&a[1])).words().to_vec()])
        .unwrap();
    binary(&c, lo)
        .extract(|a| {
            let (lo, hi) = split::native::<128, 64, 64>(u(&a[0]));
            vec![lo.words().to_vec(), hi.words().to_vec()]
        })
        .unwrap();
    assert_eq!(c.witness.bits, 384);
    assert_eq!(c.field.rows.len(), 1);
    assert_eq!(
        c.definitions()
            .iter()
            .filter(|d| matches!(d.as_ref(), AffineDefinition::FieldScale(_)))
            .count(),
        1
    );
    let x = E::new(42, 1 << 63);
    let y = E::new(17, 19);
    let w = c.reference(&[&[x.c0, x.c1], &[y.c0, y.c1]]);
    let v = k * E::new(x.c0 ^ y.c0, x.c1 ^ y.c1);
    let p = k * E::new(v.c0 ^ 0x88, v.c1 ^ 0x55);
    let product = p * y;
    assert_eq!(c.evaluate(zero, &w), [0, 0]);
    assert_eq!(c.evaluate(z, &w), [product.c0, product.c1]);
    let d = c.declaration();
    assert_eq!(d.evaluate(Image::Field(0), &w), [p.c0, p.c1]);
    assert_eq!(d.evaluate(Image::Left, &w), [p.c1, p.c0]);
    assert_eq!(d.evaluate(Image::Right, &w), [p.c0, p.c1]);
    assert!(c.satisfies(&w));
}

#[test]
fn scale_checks_even_simplified_inputs() {
    for foreign in [false, true] {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[64]);
                let x = if foreign {
                    let mut other = Builder::new(&(), &[128]);
                    other.to_wtns(other.unconstr_input(0))
                } else {
                    b.to_wtns(b.unconstr_input(0))
                };
                b.field_scale(x, rcs::E::new(0, 0));
            })
            .is_err()
        );
    }
}

#[affine]
fn mixed_widths<const N: usize, const M: usize>(x: U<N>, y: U<M>, z: U<{ N / M }>) -> U<{ N * 2 }> {
    (x ^ y.extend::<N>() ^ z.extend::<N>()).concat(x)
}

#[affine]
fn buffers(x: &[u8], lo: &mut [u8], hi: &mut [u8]) {
    let (a, b) = x.split_at(lo.len());
    lo.copy_from_slice(a);
    hi.copy_from_slice(b);
}

#[test]
fn infer_and_validate_width_arithmetic() {
    let mut b = Builder::new(&(), &[64, 16, 4]);
    let [x, y, z] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let r = b.apply(mixed_widths, (x, y, z));
    assert_eq!(r.bits(), 128);
    let (lo, hi) = b.apply(buffers, (x, 32, 32));
    assert_eq!((lo.bits(), hi.bits()), (32, 32));
    let c = b.finish();
    assert_eq!(binary(&c, r).native.widths, [64, 16, 4, 128]);
    for i in 0..4 {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[64, 16, 4]);
                let [x, y, z] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
                match i {
                    0 => {
                        b.apply(mixed_widths, (x, y, y));
                    }
                    1 => {
                        b.apply(mixed_widths, (y, x, z));
                    }
                    2 => {
                        b.apply(buffers, (z, 16, 16));
                    }
                    _ => {
                        b.apply(buffers, (x, 4, 32));
                    }
                }
            })
            .is_err()
        );
    }
}

#[test]
fn native_integer_semantics() {
    use std::mem::size_of;
    assert_eq!(size_of::<U<64>>(), 8);
    assert_eq!(size_of::<U<256>>(), 32);
    let nibble = U::<4>::from_words([0xfe]);
    assert_eq!((!nibble).words(), [1]);
    assert_eq!((nibble + U::<4>::from_words([2])).words(), [0]);
    assert_eq!((nibble >> 4).words(), [0]);
    let a = U::<256>::from_words([u64::MAX, u64::MAX, 0, 0]);
    let one = U::<256>::from_words([1, 0, 0, 0]);
    assert_eq!((a + one).words(), [0, 0, 1, 0]);
    assert_eq!((a + one - one), a);
    assert_eq!((a << 65).words(), [0, u64::MAX - 1, u64::MAX, 1]);
    assert_eq!((a >> 65).words(), [u64::MAX >> 1, 0, 0, 0]);
    assert_eq!((a << usize::MAX).words(), [0; 4]);
    assert!(a.bit(127));
    assert!(!a.bit(128));
    assert_eq!(a.low::<128>().concat::<128, 256>(a.high::<128>()), a);
}

#[test]
fn native_non_power_of_two_storage_and_wrapping() {
    assert_eq!(size_of::<U<1>>(), 1);
    assert_eq!(size_of::<U<3>>(), 1);
    assert_eq!(size_of::<U<9>>(), 2);
    assert_eq!(size_of::<U<21>>(), 4);
    assert_eq!(size_of::<U<48>>(), 8);
    assert_eq!(size_of::<U<65>>(), 16);
    assert_eq!(size_of::<U<129>>(), 24);
    assert_eq!(size_of::<U<65535>>(), 8192);
    assert_eq!(size_of::<U<65536>>(), 8192);
    assert_eq!(U::<3>::from_words([0xff]).words(), [7]);
    let x = U::<21>::from_words([u64::MAX]);
    let one = U::<21>::from_words([1]);
    assert_eq!((x + one).words(), [0]);
    assert_eq!((!one).words(), [(1 << 21) - 2]);
    assert_eq!((x << 20).words(), [1 << 20]);
    assert_eq!((x >> 21).words(), [0]);
    assert_eq!((x ^ one).words(), (!one).words());
    let a = U::<65>::from_words([u64::MAX, u64::MAX]);
    assert_eq!(a.words(), [u64::MAX, 1]);
    assert_eq!((a << 64).words(), [0, 1]);
    assert_eq!((a >> 1).words(), [u64::MAX, 0]);
    let zero = U::<129>::from_words([0; 3]);
    let unit = U::<129>::from_words([1, 0, 0]);
    assert_eq!((zero - unit).words(), [u64::MAX, u64::MAX, 1]);
    assert_eq!((!zero + unit).words(), [0; 3]);
    assert_eq!(((unit << 128) >> 127).words(), [2, 0, 0]);
    assert_eq!((unit << 129).words(), [0; 3]);
    assert_eq!(a.extend::<129>().words(), [u64::MAX, 1, 0]);
}

#[test]
fn affine_probe_normalizes_partial_limbs() {
    let outputs = rcs::dsl::build::affine::probe("not65", &[65], &[65], |inputs| {
        assert!(inputs[0][1] <= 1);
        vec![not::native::<65>(u(&inputs[0])).words().to_vec()]
    })
    .unwrap();
    assert_eq!(outputs[0].constant, [u64::MAX, 1]);
    assert_eq!(outputs[0].terms[0].length, 65);
}

#[test]
fn split_rejects_empty_or_out_of_range_parts_at_build_time() {
    for k in [0, 21, 22, usize::MAX] {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[]);
                let x = b.constant(21, &[0]);
                b.apply(split, (x, k));
            })
            .is_err()
        );
    }
}

#[test]
fn unequal_split_and_join_match_matrix_rows() {
    use rcs::dsl::build::uint::{Storage, Width};
    fn check<const N: usize, const K: usize, const H: usize>()
    where
        Width<N>: Storage,
        Width<K>: Storage,
        Width<H>: Storage,
    {
        let mut b = Builder::new(&(), &[N]);
        let x = b.to_wtns(b.unconstr_input(0));
        let (lo, hi) = b.apply(split, (x, K));
        let joined = b.apply(join, (lo, hi));
        assert_eq!((lo.bits(), hi.bits(), joined.bits()), (K, H, N));
        b.left(&[joined]);
        let c = b.finish();
        let halves = binary(&c, lo);
        assert_eq!(halves.native.widths, [N, K, H]);
        halves
            .extract(|args| {
                let (l, h) = split::native::<N, K, H>(u(&args[0]));
                vec![l.words().as_ref().to_vec(), h.words().as_ref().to_vec()]
            })
            .unwrap();
        let combined = binary(&c, joined);
        assert_eq!(combined.native.widths, [K, H, N]);
        combined
            .extract(|args| {
                let v = join::native::<K, H, N>(u(&args[0]), u(&args[1]));
                vec![v.words().as_ref().to_vec()]
            })
            .unwrap();

        let value = u::<N>(&vec![0xb3a1_1257_aec3_08d1; N.div_ceil(64)]);
        let (l, h) = split::native::<N, K, H>(value);
        for i in 0..N {
            assert_eq!(if i < K { l.bit(i) } else { h.bit(i - K) }, value.bit(i));
        }
        assert_eq!(join::native::<K, H, N>(l, h), value);
        let w = c.reference(&[value.words().as_ref()]);
        assert_eq!(c.evaluate(lo, &w), l.words().as_ref());
        assert_eq!(c.evaluate(hi, &w), h.words().as_ref());
        assert_eq!(c.declaration().evaluate(Image::Left, &w), w);
    }
    check::<63, 17, 46>();
    check::<65, 1, 64>();
    check::<129, 64, 65>();
    check::<129, 65, 64>();
    check::<193, 127, 66>();
}
