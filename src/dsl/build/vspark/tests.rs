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
    let [a, b21, x] = [0, 1, 2].map(|i| b.witness_input(i));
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
    // Poison padding within both wide and subword slots.
    w[2] |= !1;
    w[3] = u64::MAX;
    w[4] |= (0x7ff << 21) | (1 << 35);
    let p = check(&c, &w);
    let zero = p.components[0].map(Image::Boolean(2));
    assert!(matches!(p.dictionary.get(zero.matrix()), Matrix::Sum{terms,..} if terms.is_empty()));
    assert_eq!(zero.constant(), &[0; 4]);
}

#[test]
fn field_scaling_preserves_bias_and_shares_blocks_across_components() {
    let mut b = Builder::new(&(), &[128]);
    let x = b.witness_input(0);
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
fn constant_only_images_need_no_witness_columns() {
    let mut b = Builder::new(&(), &[]);
    let x = b.constant(21, &[0x1fffff]);
    b.left(&[x]);
    let p = check(&b.finish(), &[]);
    assert_eq!(p.evaluate(0, Image::Left, &[]), [0x1fffff]);
}
