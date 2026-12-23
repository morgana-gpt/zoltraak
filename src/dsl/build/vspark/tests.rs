use super::*;
use crate::E;
use crate::dsl::build::{
    AffineDefinition, Builder, BuiltComponent, U,
    primitives::{join, not, split, xor},
};
use crate::vspark::Matrix;

fn check(c: &BuiltComponent, w: &[u64]) -> ProgramMatrices {
    let mut dictionary = Dictionary::default();
    let component = lower::component(c, &mut dictionary, &mut Mode::Recursive(Default::default()));
    let program = ProgramMatrices {
        dictionary,
        components: vec![component],
    };
    let sparse = c.declaration();
    for image in IMAGES {
        assert_eq!(
            program.evaluate(0, image, w),
            sparse.evaluate(image, w),
            "{image:?}"
        );
    }
    program
}

#[test]
fn padding_unequal_slices_and_cancellation() {
    let mut b = Builder::new(&(), &[3, 21, 129]);
    let [a, b21, x] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (lo, hi) = b.apply(split, (x, 65));
    let swapped = b.apply(join, (hi, lo));
    let y = b.apply(not, swapped);
    let cancelled = b.apply(xor, (y, y));
    b.assert_and(x, y, cancelled);
    b.left(&[a, b21, y, hi, lo]);
    b.right(&[b21, a, swapped]);
    let c = b.finish();
    for def in c.definitions() {
        let AffineDefinition::Binary(d) = def.as_ref() else {
            unreachable!()
        };
        d.extract(|v| {
            let wide = |index: usize| U::<129>::from_words(v[index].as_slice().try_into().unwrap());
            match d.native.path.rsplit("::").next().unwrap() {
                "split" => {
                    let (l, h) = split::native::<129, 65, 64>(wide(0));
                    vec![l.words().to_vec(), h.words().to_vec()]
                }
                "join" => vec![
                    join::native::<64, 65, 129>(
                        U::from_words([v[0][0]]),
                        U::from_words([v[1][0], v[1][1]]),
                    )
                    .words()
                    .to_vec(),
                ],
                "not" => vec![not::native::<129>(wide(0)).words().to_vec()],
                "xor" => vec![xor::native::<129>(wide(0), wide(1)).words().to_vec()],
                _ => unreachable!(),
            }
        })
        .unwrap();
    }
    let mut w = c.reference(&[&[5], &[131], &[0x123, 0xabcd, 1]]);
    // The final word contains 21 and 3 bits in padded slots, then bit 128
    // of the wide witness. Poison both subword gaps within the matrix width.
    assert_eq!(c.witness.bits, 165);
    w[2] |= (0x7ff << 21) | (1 << 35);
    let p = check(&c, &w);
    let zero = p.components[0].map(Image::Boolean(2));
    assert!(matches!(p.dictionary.get(zero.matrix()), Matrix::Sum{terms,..} if terms.is_empty()));
    assert_eq!(zero.constant(), &[0; 3]);
}

#[test]
fn permutation_is_direct_concatenation_even_across_scopes() {
    let mut b = Builder::new(&(), &[96, 96]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let [call, message] = [1, 5].map(|tag| b.constant(3, &[tag]));
    b.left(&[call, x]);
    b.left(&[message, y]);
    b.right(&[call, x]);
    b.allocation_group("message", |b| b.right(&[message, y]));
    let c = b.finish();
    let w = c.reference(&[&[u64::MAX, 22], &[33, 0xffff_ffff]]);
    assert_eq!(w, [u64::MAX, 33, 0xffff_ffff_0000_0016]);
    let maps = check(&c, &w);
    // [tag:3, x:96, tag:3, y:96]. Compare raw words independently of Layout::read.
    let expected = [
        1 | (u64::MAX << 3),
        7 | (22 << 3) | (5 << 35) | (33 << 38),
        u64::MAX << 38,
        0x3f,
    ];
    for (side, image) in c.permutation.iter().zip([Image::Left, Image::Right]) {
        assert_eq!(side.layout.bits, 198);
        assert_eq!(side.layout.offset(side.tuples[1][0].location), 99);
        assert_eq!(maps.evaluate(0, image, &w), expected);
    }
}

#[test]
fn field_scaling_preserves_bias_and_shares_blocks_across_components() {
    let mut b = Builder::new(&(), &[128]);
    let x = b.to_wtns(b.unconstr_input(0));
    let k = E::new(0x8000_0000_0000_0001, 3);
    let a = b.field_scale(x, k);
    let bias = b.constant(128, &[9, 17]);
    let scaled = b.field_scale(bias, k);
    b.assert_field_mul(a, scaled, x);
    b.left(&[a]);
    let c = b.finish();
    let mut p = check(&c, &[42, 77]);
    let count = p.dictionary.entries().len();
    assert!(
        p.dictionary
            .entries()
            .any(|(_, m)| matches!(m, Matrix::MulPower(63)))
    );
    assert!(
        !p.dictionary
            .entries()
            .any(|(_, m)| matches!(m, Matrix::Binary { .. }))
    );
    let other = lower::component(
        &c,
        &mut p.dictionary,
        &mut Mode::Recursive(Default::default()),
    );
    assert_eq!(count, p.dictionary.entries().len());
    assert_eq!(other.left, p.components[0].field[0]);
    let result = k * E::new(9, 17);
    assert_eq!(other.field[1].constant(), &[result.c0, result.c1]);
}

#[test]
fn distinct_field_constants_share_partial_sums() {
    let mut b = Builder::new(&(), &[128]);
    let x = b.to_wtns(b.unconstr_input(0));
    // Share low powers across distinct constants, including the short top
    // window. The single-use windows must still evaluate after inlining.
    let values = [0x3f01, 0x3f02, 0x3f04, 0xf000_0000_0000_3f08]
        .map(|mask| b.field_scale(x, E::new(mask, 0)));
    b.left(&values);
    let built = BuiltProgram::link(0, 1, 0, vec![("scales", b.finish())]);
    let flat = built.lower_vspark_flat();
    let recursive = built.lower_vspark();
    assert!(recursive.stats().placements < flat.stats().placements);
    for i in 0..128 {
        let mut input = [0; 2];
        input[i / 64] = 1 << (i % 64);
        assert_eq!(
            recursive.evaluate(0, Image::Left, &input),
            flat.evaluate(0, Image::Left, &input)
        );
    }
}

#[test]
fn constant_only_images_need_no_witness_columns() {
    let mut b = Builder::new(&(), &[]);
    let x = b.constant(21, &[0x1fffff]);
    b.left(&[x]);
    let p = check(&b.finish(), &[]);
    assert_eq!(p.evaluate(0, Image::Left, &[]), [0x1fffff]);
}

#[test]
fn construction_checks_constants_and_every_column_after_inlining() {
    use crate::vspark::Term;
    let mut b = Builder::new(&(), &[128]);
    let x = b.to_wtns(b.unconstr_input(0));
    b.left(&[x]);
    let built = BuiltProgram::link(0, 1, 0, vec![("copy", b.finish())]);
    let mut maps = built.lower_vspark();
    let check = |maps: &ProgramMatrices| built.sparse_images(Some(maps), |_, _, _, _| {});
    let copy = maps.components[0].left.matrix();
    maps.components[0].left = maps.dictionary.affine(copy, vec![0, 1 << 63]);
    assert!(check(&maps).is_err());

    // The two coefficients straddle both a source and a target word.
    // One placement corrupts the copy. Two placements cancel exactly.
    let extra = maps.dictionary.intern(Matrix::Binary {
        rows: 2,
        cols: 2,
        entries: Box::new([0, 65]),
    });
    let mut terms = vec![Term {
        source: 0,
        target: 0,
        matrix: copy,
    }];
    for copies in 1..=2 {
        terms.push(Term {
            source: 63,
            target: 63,
            matrix: extra,
        });
        let m = maps.dictionary.intern(Matrix::Sum {
            rows: 128,
            cols: 128,
            terms: terms.clone(),
        });
        maps.components[0].left = maps.dictionary.affine(m, vec![0; 2]);
        assert_eq!(check(&maps).is_ok(), copies == 2);
    }
}
