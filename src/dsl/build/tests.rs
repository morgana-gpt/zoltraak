use super::*;

#[test]
fn affine() {
    let mut b = Builder::new(Config::default(), &[7, 7, 0]);
    let (x, y, bit) = (b.input(0), b.input(1), b.input(2));
    let (lo, hi) = b.split(x);
    let joined = b.join(lo, hi);
    let mask = b.not(bit);
    let low = b.zero_ext_low(bit, 7);
    let high = b.zero_ext_high(bit, 7);
    let shifts =
        [0, 1, 63, 64, 65, 127, 128, usize::MAX].map(|k| (k, b.shift_up(x, k), b.shift_down(x, k)));
    let before = b.data.graph.defs.len();
    let other = b.shift_up(y, 1);
    assert_eq!(b.data.graph.defs.len(), before);
    let c = b.finish();
    assert_eq!(c.witness.bits, 257);
    assert!(c.boolean.rows.is_empty());
    let w = c.reference(&[&[7, 9], &[2, 3], &[1]]);
    assert_eq!(c.evaluate(joined, &w), [7, 9]);
    assert_eq!(c.evaluate(other, &w), [4, 6]);
    assert_eq!(c.evaluate(mask, &w), [0]);
    assert_eq!(c.evaluate(low, &w), [0, 1 << 63]);
    assert_eq!(c.evaluate(high, &w), [1, 0]);
    let x = 7u128 | (9u128 << 64);
    for (k, u, d) in shifts {
        let limbs = |v: u128| [v as u64, (v >> 64) as u64];
        assert_eq!(c.evaluate(u, &w), limbs(if k >= 128 { 0 } else { x << k }));
        assert_eq!(c.evaluate(d, &w), limbs(if k >= 128 { 0 } else { x >> k }));
    }
}

#[test]
fn constraints() {
    let mut b = Builder::new(Config::default(), &[7, 7, 7]);
    let (a, x, z) = (b.input(0), b.input(1), b.input(2));
    let p = b.field_mul(a, x);
    b.assert_field_mul(a, x, z);
    let t = b.and(a, x);
    b.assert_and(a, x, t);
    let c = b.finish();
    assert_eq!(c.field.rows.len(), 2);
    assert_eq!(c.boolean.rows.len(), 2);
    let w = c.reference(&[&[1, 0], &[4, 2], &[4, 2]]);
    assert!(c.satisfies(&w));
    assert_eq!(c.evaluate(p, &w), [4, 2]);
    let mut bad = c.reference(&[&[1, 0], &[4, 2], &[3, 2]]);
    assert!(!c.satisfies(&bad));
    bad = w;
    bad[c.witness.offset(c.location(t)) / 64] ^= 1;
    assert!(!c.satisfies(&bad));
}

#[test]
fn packing() {
    let c = Builder::new(Config::default(), &[4, 6, 3, 4, 5, 3]).finish();
    let offsets: Vec<_> = c
        .graph
        .inputs
        .iter()
        .map(|&x| c.witness.offset(c.location(x)))
        .collect();
    assert_eq!(offsets, [96, 0, 128, 112, 64, 136]);
    assert_eq!(
        c.reference(&[&[1], &[2], &[3], &[4], &[5], &[6]]),
        [2, 5 | (1 << 32) | (4 << 48), 0x603]
    );
    assert_eq!(
        Builder::new(Config::default(), &[4, 6])
            .finish()
            .witness
            .stride_words
            * 4,
        8
    );
    assert_eq!(
        Builder::new(Config::default(), &[])
            .finish()
            .witness
            .stride_words,
        0
    );
}

#[test]
fn invalid() {
    for case in 0..7 {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(Config::default(), &[0, 1]);
                let x = b.input(0);
                match case {
                    0 => {
                        b.split(x);
                    }
                    1 => {
                        b.zero_ext_low(b.input(1), 0);
                    }
                    2 => {
                        b.xor(x, b.input(1));
                    }
                    3 => {
                        b.not(Builder::new(Config::default(), &[0]).input(0));
                    }
                    4 => {
                        Builder::new(
                            Config {
                                field_bits: 7,
                                call_perm_id: 1,
                            },
                            &[],
                        );
                    }
                    5 => {
                        b.zero_ext_high(x, usize::BITS as usize);
                    }
                    _ => {
                        Builder::new(Config::default(), &[63, 63]).finish();
                    }
                }
            })
            .is_err()
        );
    }
}

#[test]
fn declarations() {
    let mut b = Builder::new(Config::default(), &[7, 7, 4]);
    let (x, y, addr) = (b.input(0), b.input(1), b.input(2));
    let (lo, hi) = b.split(x);
    let reversed = b.join(hi, lo);
    let v = b.not(reversed);
    let u = b.shift_down(y, 13);
    let z = b.xor(v, u);
    let t = b.and(z, x);
    let f = b.field_mul(t, y);
    let previous = b.constant(6, &[0]);
    let time = b.constant(6, &[1]);
    b.left(1, &[addr, time, lo]);
    b.right(1, &[addr, previous, hi]);
    b.left(2, &[x, f]);
    b.right(2, &[x, f]);
    let c = b.finish();
    let w = c.reference(&[&[7, 15], &[99, 23], &[42]]);
    let d = c.declaration();
    assert_eq!(d.maps.len(), 10);
    for (image, expr) in [
        (Image::Boolean(0), z),
        (Image::Boolean(1), x),
        (Image::Boolean(2), t),
        (Image::Field(0), t),
        (Image::Field(1), y),
        (Image::Field(2), f),
    ] {
        assert_eq!(d.evaluate(image, &w), c.evaluate(expr, &w));
    }
    assert_eq!(d.evaluate(Image::Left(1), &w), [1, 7, 42]);
    assert_eq!(d.evaluate(Image::Right(1), &w), [0, 15, 42]);
    assert_eq!(
        d.evaluate(Image::Left(2), &w),
        d.evaluate(Image::Right(2), &w)
    );
}

#[test]
#[should_panic(expected = "incompatible permutation tuple")]
fn tuple_mismatch() {
    let mut b = Builder::new(Config::default(), &[6, 5]);
    b.left(1, &[b.input(0)]);
    b.right(1, &[b.input(1)]);
}

#[component(inputs=[4,6])]
fn child(b: &mut Builder) {
    b.right(
        b.config().call_perm_id,
        &[id!(child), b.input(0), b.input(1)],
    );
    b.outputs(&[b.input(1)]);
}
#[component(inputs=[4,6])]
fn parent(b: &mut Builder) {
    let args = [b.input(0), b.input(1)];
    let r = b.input(1);
    b.left(b.config().call_perm_id, &[id!(child), args[0], r]);
}
component_registry!(BUNDLE:[child as leaf]);
component_registry!(ALL:[parent,...BUNDLE]);
program_registry!(ALL);
#[test]
fn relink() {
    let other = component_registry!(...BUNDLE,parent=1,);
    for (r, root) in [(PROGRAM_REGISTRY, 0), (other, 1)] {
        let p = r.target(parent::ID).build(Config::default()).unwrap();
        assert_eq!(p.root, root);
        assert_eq!(p.symbols, r.symbols::<2>());
        assert_eq!(p.symbols[1 - root], child::ID);
        let c = &p.components[1 - root];
        assert!(c.graph.advice.is_empty());
        let w = c.reference(&[&[1], &[123]]);
        assert_eq!(
            c.declaration().evaluate(Image::Right(0), &w),
            [(1 - root) as u64, 123, 1]
        );
    }
    let bad = component_registry!(parent = 0, child = 0,);
    assert!(bad.target(parent::ID).build(Config::default()).is_err());
    let missing = component_registry!(parent,);
    assert!(missing.target(parent::ID).build(Config::default()).is_err());
}
