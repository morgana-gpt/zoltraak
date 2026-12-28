use rcs::dsl::build::{
    Builder, BuiltComponent, Program,
    helpers::{assert_mul, mul},
};

#[test]
#[should_panic(expected = "width mismatch")]
fn mismatched_operands() {
    let mut b = Builder::new(&(), &[21, 22]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    mul(&mut b, x, y);
}

#[test]
#[should_panic(expected = "expected a full-width product")]
fn truncated_claim() {
    let mut b = Builder::new(&(), &[21, 21, 41]);
    let [x, y, p] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    assert_mul(&mut b, x, y, p);
}

fn generate<const M: usize>(id: usize, inputs: &[u64]) -> ([u64; M], Box<[u64]>) {
    let (records, out) = witness::wg1_at::<M>(&mut (), id, inputs);
    assert_eq!(records.len(), 1);
    assert!(records[0].advice().is_empty());
    let images = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ))
    .images;
    let [a, b, c] = &images.boolean;
    for i in 0..a.len() {
        assert_eq!(a[i] & b[i], c[i]);
    }
    (out, images.witness)
}

fn valid<const M: usize>(
    c: &BuiltComponent,
    id: usize,
    inputs: &[u64],
    expected: [u64; M],
) -> Box<[u64]> {
    let (out, w) = generate::<M>(id, inputs);
    assert_eq!(out, expected);
    assert!(c.satisfies(&w));
    assert_eq!(c.evaluate_outputs(&w), [Some(expected.to_vec())]);
    w
}

#[test]
fn full_products() {
    let built = program::Target::build();
    let discovery = built.emit_wg1::<<program::Target as Program>::Config>();
    assert!(discovery.contains("::multiply::product::invoke_native::<21,42>"));
    assert!(!discovery.contains("::multiply::accumulators::invoke"));
    assert!(!discovery.contains("::multiply::advance::invoke"));
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    for (n, id) in [
        (1, witness::id!(program::mul1)),
        (2, witness::id!(program::mul2)),
        (3, witness::id!(program::mul3)),
    ] {
        let c = &built.components[id];
        for x in 0..1 << n {
            for y in 0..1 << n {
                let w = valid(c, id, &[x, y], [x * y]);
                if n == 3 {
                    // Try every product and internal accumulator with the AND rows fixed.
                    let offsets: Vec<_> = c
                        .witnesses()
                        .map(|v| c.witness.offset(v.location))
                        .collect();
                    for dp in 0..64u64 {
                        for da in 0..8u64 {
                            let guess = w[0] ^ (dp << offsets[2]) ^ (da << offsets[4]);
                            assert_eq!(c.satisfies(&[guess]), dp == 0 && da == 0);
                        }
                    }
                }
            }
        }
    }
    let id = witness::id!(program::mul21);
    let c = &built.components[id];
    assert_eq!(c.boolean.rows.len(), 2);
    assert!(c.boolean.rows.iter().all(|r| r[0].location.bits == 441));
    assert_eq!(c.witness.bits, 32 + 32 + 64 + 441 + 399);
    assert_eq!(c.witness.stride_words, 16);
    assert_eq!(c.boolean.layout.bits, 882);
    assert_eq!(c.boolean.layout.stride_words, 14);
    let x = (1u64 << 21) - 1;
    let y = x - 2;
    let mut w = valid(c, id, &[x, y], [x * y]);
    for v in c.witnesses().skip(2) {
        for i in 0..v.location.bits {
            let bit = c.witness.bit_offset(v.location, i);
            w[bit / 64] ^= 1 << (bit % 64);
            assert!(!c.satisfies(&w), "auxiliary bit {bit}");
            w[bit / 64] ^= 1 << (bit % 64);
        }
    }
    let check = witness::id!(program::check21);
    let relation = &built.components[check];
    assert_eq!(relation.witness.bits, c.witness.bits);
    for delta in [0, 1, 1 << 20, 1 << 21, 1 << 41] {
        let (records, []) = witness::wg1_at::<0>(&mut (), check, &[x, y, (x * y) ^ delta]);
        let images = writer::write(writer::allocate(
            &records,
            1,
            &writer::BalancedStaticScheduler,
        ))
        .images;
        assert_eq!(relation.satisfies(&images.witness), delta == 0);
        let [a, b, c] = &images.boolean;
        assert_eq!((0..a.len()).all(|i| a[i] & b[i] == c[i]), delta == 0);
    }
    let mut seed = 0x8100_abcd_3579_4058u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (a, b) in [(0, u64::MAX), (u64::MAX, u64::MAX), (1 << 63, 1 << 63)]
        .into_iter()
        .chain((0..64).map(|_| (next(), next())))
    {
        valid(c, id, &[a & x, b & x], [(a & x) * (b & x)]);
        let word = witness::id!(program::mul64);
        let p = a as u128 * b as u128;
        valid(
            &built.components[word],
            word,
            &[a, b],
            [p as u64, (p >> 64) as u64],
        );
        let wide = witness::id!(program::mul65);
        let (h, k) = (a & 1, b & 1);
        let mid = (p >> 64) + a as u128 * k as u128 + b as u128 * h as u128;
        let mut w = valid(
            &built.components[wide],
            wide,
            &[a, h, b, k],
            [p as u64, mid as u64, (mid >> 64) as u64 + h * k],
        );
        if a == u64::MAX && b == u64::MAX {
            let c = &built.components[wide];
            for v in c.witnesses().skip(2) {
                let bit = c.witness.bit_offset(v.location, v.location.bits - 1);
                w[bit / 64] ^= 1 << (bit % 64);
                assert!(!c.satisfies(&w));
                w[bit / 64] ^= 1 << (bit % 64);
            }
        }
    }
}
