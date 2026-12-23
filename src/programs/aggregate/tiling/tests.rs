use super::*;
use crate::{Statement, Verifier, dsl, verifier};

#[test]
fn heap_address_is_bound_to_the_aligned_suffix() {
    use address::Width::{Fixed, Selected};
    let mut b = Builder::new(3, 1);
    let input = wires(0, 3);
    let width = table(&mut b, &input[0], 4);
    let free = table(&mut b, &input[1], 4);
    let byte = b.bits(&input[2], W);
    let packed = address::certify(
        &mut b,
        [&byte, &[], &[], &[]],
        [Selected(&width), Fixed(0), Fixed(0), Fixed(0)],
        [Selected(&free), Fixed(0), Fixed(0), Fixed(0)],
    );
    let Definition { body, .. } = b.finish(Some(0), packed);
    let dsl = dsl::Program::compile(0, vec![body]).unwrap();
    let key =
        Verifier::naive(verifier::Program::from_rcs(&dsl.source, Default::default()).unwrap())
            .unwrap();
    // Include both suffix boundaries, a partial chunk and the largest heap index.
    for (n, u, byte, index, valid) in [
        (0, 0, 0, 1, true),
        (8, 8, 0, 1, true),
        (W as u64, 0, (1 << W) - 1, (2 << W) - 1, true),
        (5, 2, 12, 11, true),
        (5, 2, 12, 10, false),
        (5, 2, 13, 11, false),
    ] {
        let args = [n, u, byte];
        let run = dsl.run(0, &args, |_, _, _, _| Ok(vec![index])).unwrap();
        let st = Statement {
            counts: vec![1],
            left: vec![vec![0, 0, n, u, byte, index]],
            right: vec![],
            log_inv_rate: 1,
        };
        let (h, words) = verifier::pack_frames(key.program(), &run.frames).unwrap();
        let proof = key.prove(&st, &h, &words).unwrap();
        assert_eq!(
            key.verify(&st, &h, &proof).is_ok(),
            valid,
            "{args:?}, index {index}"
        );
    }
}

#[test]
fn inline_cell_counters_must_advance_without_wraparound() {
    let layout = Layout {
        components: 64,
        x: 15,
        a: 17,
        z: 6,
        slots: 7,
        word_bits: 8,
        gamma: 192,
    };
    let Definition { inputs, body, .. } = tile::definition(layout, tile::Kind::Word);
    let dsl = dsl::Program::compile(0, vec![body]).unwrap();
    let checks = dsl.source.components[0].local_r1cs().unwrap();
    for (prev, next, valid) in [
        (0, 1, true),
        (u32::MAX - 1, u32::MAX, true),
        (7, 7, false),
        (u32::MAX, 0, false),
    ] {
        let counter = u64::from(prev) | (u64::from(next) << 32);
        let run = dsl
            .run(0, &vec![0; inputs], |_, _, _, n| {
                Ok([counter, 1, 0].repeat(n / 3))
            })
            .unwrap();
        let row = &run.frames[0][0];
        let bit =
            |x: &crate::description::AffineBit| WordSource::Affine(vec![x.clone()]).evaluate(row);
        assert_eq!(
            checks
                .left
                .iter()
                .zip(&checks.right)
                .zip(&checks.add)
                .all(|((a, b), c)| bit(a) & bit(b) == bit(c)),
            valid
        );
    }
}
