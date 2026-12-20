//! Test extraction through the public macro, as a downstream component would.
use rcs::dsl::build::affine::{Argument, Shape};
use rcs::dsl::build::{AffineCache, AffineTerm, affine};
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
    let d = mix::define(&mut AffineCache::default()).unwrap();
    assert_eq!(d.input_bits, [64, 64]);
    assert_eq!(d.outputs[0].n, 6);
    assert_eq!(d.outputs[0].constant, 0);
    assert_eq!(
        d.outputs[0].terms,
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
    assert_eq!(d.evaluate(&[3, 5]), [mix(3, 5) as u128]);
}

#[affine]
fn overlap(x: u8) -> u8 {
    !(x ^ ((x & 0b0110_1011) << 1))
}

#[test]
fn separated_runs_on_same_diagonal() {
    let d = overlap::define(&mut AffineCache::default()).unwrap();
    assert_eq!(d.outputs[0].constant, 255);
    let runs: Vec<_> = d.outputs[0]
        .terms
        .iter()
        .map(|t| (t.src_offset, t.dst_offset, t.length))
        .collect();
    assert_eq!(runs, [(0, 0, 8), (0, 1, 2), (3, 4, 1), (5, 6, 2)]);
    for x in 0..=255u8 {
        assert_eq!(d.evaluate(&[x.into()]), [overlap(x).into()]);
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
    let mut cache = AffineCache::default();
    let a = rotate::define(&mut cache, false, 8).unwrap();
    let probes = PROBES.load(Ordering::Relaxed);
    assert!(probes > 65);
    let same = rotate::define(&mut cache, false, 8).unwrap();
    assert!(Arc::ptr_eq(&a, &same));
    assert_eq!(probes, PROBES.load(Ordering::Relaxed));
    let b = rotate::define(&mut cache, true, 8).unwrap();
    let c = rotate::define(&mut cache, false, 4).unwrap();
    assert_eq!(a.input_bits, [64]);
    assert_eq!(a.evaluate(&[1]), [256]);
    assert_eq!(b.evaluate(&[1]), [1 << 56]);
    assert_eq!(c.evaluate(&[1]), [16]);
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
    let d = nested::define(&mut AffineCache::default()).unwrap();
    assert_eq!(d.input_bits, [16, 16, 1, 128]);
    assert_eq!(d.outputs[3].terms[0].length, 128);
    assert_eq!(d.evaluate(&[12, 3, 1, 9]), [15, 3, 0, !9u128]);
}

#[affine]
fn constant(#[constant] x: i8) -> i8 {
    x
}

#[test]
fn constant_without_wires() {
    let d = constant::define(&mut AffineCache::default(), -2).unwrap();
    assert_eq!(d.evaluate(&[]), [254]);
    assert!(d.outputs[0].terms.is_empty());
}

#[affine]
fn nonlinear(x: u8, y: u8) -> (u8, u8) {
    (x ^ y, x & y)
}

#[test]
fn reject_bad_output_and_return_counterexample() {
    let mut cache = AffineCache::default();
    for _ in 0..2 {
        let err = nonlinear::define(&mut cache).unwrap_err();
        assert_eq!(err.output, 1);
        assert_eq!(err.inputs, [255, 255]);
        assert_eq!(err.native, 255);
        assert_eq!(err.extracted, 0);
    }
}
