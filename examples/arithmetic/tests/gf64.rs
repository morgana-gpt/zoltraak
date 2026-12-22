use rcs::dsl::build::{Builder, Image, Program, helpers::gf64};
use rcs::vspark::{Dictionary, Matrix, MatrixId};

// Independent shift-and-XOR reference, with X^64 = X^4 + X^3 + X + 1.
fn reference(mut x: u64, mut y: u64) -> u64 {
    let mut p = 0;
    while y != 0 {
        if y & 1 != 0 {
            p ^= x;
        }
        y >>= 1;
        x = (x << 1) ^ if x >> 63 != 0 { 0x1b } else { 0 };
    }
    p
}

fn powers(dict: &Dictionary, id: MatrixId, out: &mut Vec<u32>) {
    match dict.get(id) {
        Matrix::MulPower(k) => out.push(*k),
        Matrix::Sum { terms, .. } => {
            for t in terms {
                powers(dict, t.matrix, out);
            }
        }
        Matrix::Binary { .. } => panic!("base-field coefficient was expanded into a binary matrix"),
    }
}

#[test]
fn constants_and_claimed_products() {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let maps = witness::vspark::PROGRAM.load();
    let id = witness::id!(program::check_base_product);
    let c = &p.components[id];
    assert_eq!(c.witness.bits, 128);
    assert_eq!(c.field.rows.len(), 1);
    assert!(c.boolean.rows.is_empty());
    let factor = maps.components[id].map(Image::Field(1));
    let mut ks = vec![];
    powers(&maps.dictionary, factor.matrix(), &mut ks);
    ks.sort_unstable();
    assert_eq!(ks, [0, 1, 63]);
    assert_eq!(factor.constant(), [1, 0]);
    let affine = witness::id!(program::base_affine);
    let a = &p.components[affine];
    assert_eq!(a.witness.bits, 128);
    assert!(a.boolean.rows.is_empty() && a.field.rows.is_empty());
    for x in [0, 1, u64::MAX, 0x1234_5678_9abc_def0]
        .into_iter()
        .chain((0..64).map(|i| 1 << i))
    {
        let y = reference(program::SCALE, x) ^ 1;
        let (frames, results) = witness::wg1_at::<7>(&mut (), affine, &[x, y]);
        assert_eq!(results, [x ^ y, x ^ y ^ 0x1234, y, y, 0, 0, x]);
        assert!(frames[0].advice().is_empty());
        let values: Vec<_> = a
            .evaluate_outputs(&[x, y])
            .into_iter()
            .flat_map(Option::unwrap)
            .collect();
        assert_eq!(values, results);
        for delta in [0, 1, 1 << 63] {
            let z = reference(x, y) ^ delta;
            let (records, []) = witness::wg1_at::<0>(&mut (), id, &[x, z]);
            let images = writer::write(writer::allocate(
                &records,
                1,
                &writer::BalancedStaticScheduler,
            ))
            .images;
            assert_eq!(&*images.witness, &[x, z]);
            assert_eq!(c.satisfies(&images.witness), delta == 0);
            for (i, v) in [x, y, z].into_iter().enumerate() {
                assert_eq!(&*images.field[i], &[v, 0]);
                assert_eq!(maps.evaluate(id, Image::Field(i), &images.witness), [v, 0]);
            }
            assert_eq!(&*images.permutation[0], &[reference(2, x)]);
        }
    }
}

#[test]
fn every_basis_product_uses_one_witness_word() {
    let id = witness::id!(program::base_product);
    let mut records = Vec::new();
    let mut expected = vec![];
    for i in 0..64 {
        for j in 0..64 {
            let (x, y) = (1u64 << i, 1u64 << j);
            let z = reference(x, y);
            let (frames, [p]) = witness::wg1_at::<1>(&mut (), id, &[x, y]);
            assert_eq!(p, z);
            assert!(frames[0].advice().is_empty());
            records.extend(frames);
            expected.push([x, y, z]);
        }
    }
    let write = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
        .images
    };
    let images = write(1);
    assert_eq!(images, write(4));
    assert_eq!(images.witness.len(), 3 * expected.len());
    for (j, words) in expected.into_iter().enumerate() {
        assert_eq!(images.witness[3 * j..3 * j + 3], words);
        for (i, v) in words.into_iter().enumerate() {
            assert_eq!(images.field[i][2 * j..2 * j + 2], [v, 0]);
        }
    }
}

#[test]
#[should_panic(expected = "GF64 requires a 64-bit operand")]
fn reject_wrong_width_even_for_zero_multiplier() {
    let mut b = Builder::new(&(), &[63]);
    let x = b.to_wtns(b.unconstr_input(0));
    gf64::mul_const(&mut b, x, 0);
}
