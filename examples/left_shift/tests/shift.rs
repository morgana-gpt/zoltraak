use rcs::dsl::build::{Image, Program};

#[test]
fn all_shifts_match_native_and_satisfy_the_relation() {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let component = &built.components[0];
    let mut records = Vec::new();
    let mut expected = Vec::new();
    for x in [0u64, 1, 1 << 63, 0x0123456789abcdef, u64::MAX] {
        for shift in 0..64 {
            let (frames, output) = witness::wg1(&mut (), &[x, shift]);
            records.extend(frames);
            assert_eq!(output, [x << shift]);
            expected.push(output);
        }
    }
    let write = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
    };
    let images = write(1).images;
    assert_eq!(images, write(4).images);
    let stride = component.witness.stride_words;
    assert_eq!(stride, 5);
    assert_eq!(images.witness.len(), expected.len() * stride);
    for (j, (w, output)) in images
        .witness
        .chunks_exact(stride)
        .zip(expected)
        .enumerate()
    {
        assert!(component.satisfies(w));
        assert_eq!(component.evaluate_outputs(w), [Some(output.to_vec())]);
        // Layout is [value, shift, advised result, mask, cleared value].
        assert_eq!(w[2], output[0]);
        let mut bad = w.to_vec();
        bad[2] ^= 1;
        assert!(!component.satisfies(&bad));
        if records[j].inputs() == program::Target::inputs() {
            for i in 0..3 {
                for (image, buffer) in [
                    (Image::Boolean(i), &images.boolean[i]),
                    (Image::Field(i), &images.field[i]),
                ] {
                    let width = component.image_layout(image).stride_words;
                    assert_eq!(
                        &buffer[j * width..(j + 1) * width],
                        witness::matrices::PROGRAM.evaluate(0, image, w)
                    );
                }
            }
            let mut bad = w.to_vec();
            bad[3] ^= 1;
            assert!(!component.satisfies(&bad));
            let mut bad = w.to_vec();
            bad[1] |= 64;
            assert!(!component.satisfies(&bad));
        }
    }
}

#[test]
#[should_panic(expected = "shift < 64")]
fn invalid_shift() {
    witness::wg1(&mut (), &[1, 64]);
}

// Check discovery, constraints, and the generated writer against independent
// expected values. Re-evaluate the constraints after changing each auxiliary.
fn verify<const M: usize>(id: usize, cases: impl IntoIterator<Item = (Vec<u64>, [u64; M])>) {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let c = &built.components[id];
    let mut records = Vec::new();
    let mut expected = Vec::new();
    for (inputs, outputs) in cases {
        let (frames, actual) = witness::wg1_at::<M>(&mut (), id, &inputs);
        assert_eq!(outputs, actual, "inputs {inputs:?}");
        assert_eq!(frames.len(), 1);
        assert!(frames[0].advice().is_empty());
        records.extend(frames);
        expected.push(outputs);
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
    let stride = c.witness.stride_words;
    assert_eq!(images.witness.len(), expected.len() * stride);
    for (i, w) in images.witness.chunks_exact(stride).enumerate() {
        assert!(c.satisfies(w), "inputs {:?}", records[i].inputs());
        let actual: Vec<_> = c
            .evaluate_outputs(w)
            .into_iter()
            .flat_map(Option::unwrap)
            .collect();
        assert_eq!(actual, expected[i]);
        if i == 0 {
            for v in c.witnesses().skip(2) {
                let offset = c.witness.offset(v.location);
                let mut bad = w.to_vec();
                bad[offset / 64] ^= 1 << (offset % 64);
                assert!(!c.satisfies(&bad), "unconstrained auxiliary at {offset}");
            }
            for j in 0..3 {
                for (image, buffer) in [
                    (Image::Boolean(j), &images.boolean[j]),
                    (Image::Field(j), &images.field[j]),
                ] {
                    let width = c.image_layout(image).stride_words;
                    assert_eq!(
                        witness::matrices::PROGRAM.evaluate(id, image, w),
                        &buffer[..width]
                    );
                }
            }
        }
    }
}

#[test]
fn all_narrow_counts_and_extensions() {
    verify(
        witness::id!(program::narrow),
        (0..32u64).flat_map(|x| {
            (0..16).map(move |s| {
                let r = s % 5;
                let sign = if x >= 16 { x | !31 } else { x };
                (
                    vec![x, s],
                    [
                        (x << s) & 31,
                        x >> s,
                        ((x << r) | (x >> (5 - r))) & 31,
                        ((x >> r) | (x << (5 - r))) & 31,
                        x,
                        sign,
                    ],
                )
            })
        }),
    );
    verify(
        witness::id!(program::single_bit),
        (0..2u64).flat_map(|x| (0..2).map(move |s| (vec![x, s], [(x << s) & 1, x >> s, x, x]))),
    );
}

#[test]
fn word_counts_and_high_count_limbs() {
    let x = 0x80fe_dcba_9876_5431u64;
    verify(
        witness::id!(program::six_bit),
        (0..64u64).map(|s| {
            (
                vec![x, s],
                [
                    x << s,
                    x >> s,
                    x.rotate_left(s as u32),
                    x.rotate_right(s as u32),
                ],
            )
        }),
    );
    verify(
        witness::id!(program::long_count),
        [0, 1, 63, 64, 65, 127, 1 << 63, u64::MAX]
            .into_iter()
            .flat_map(|s| {
                [0, 1].map(move |hi| {
                    let (l, r) = if hi == 0 && s < 64 {
                        (x << s, x >> s)
                    } else {
                        (0, 0)
                    };
                    (
                        vec![x, s, hi],
                        [l, r, x.rotate_left(s as u32), x.rotate_right(s as u32)],
                    )
                })
            }),
    );
}

#[test]
fn multiword_non_power_of_two() {
    let mask = (1u128 << 65) - 1;
    verify(
        witness::id!(program::multiword),
        [0x81ea_b32c_029d_1e53u128, 1 << 64, mask]
            .into_iter()
            .flat_map(|x| {
                [0, 1, 63, 64, 65, 66, 127, 128, 129, 130, 255].map(move |s| {
                    let k = s % 65;
                    let l = x.checked_shl(s).unwrap_or(0) & mask;
                    let r = x.checked_shr(s).unwrap_or(0);
                    let rl = ((x << k) | (x >> (65 - k))) & mask;
                    let rr = ((x >> k) | (x << (65 - k))) & mask;
                    let sign = (x >> 64) as u64;
                    (
                        vec![x as u64, sign, s as u64],
                        [
                            l as u64,
                            (l >> 64) as u64,
                            r as u64,
                            (r >> 64) as u64,
                            rl as u64,
                            (rl >> 64) as u64,
                            rr as u64,
                            (rr >> 64) as u64,
                            x as u64,
                            0u64.wrapping_sub(sign),
                            sign,
                        ],
                    )
                })
            }),
    );
}
