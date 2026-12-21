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
            let mut output = [0];
            records.extend(witness::wg1(&mut (), &[x, shift], &mut output));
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
    assert_eq!(images.witness.len(), expected.len() * stride);
    for (j, (w, output)) in images
        .witness
        .chunks_exact(stride)
        .zip(expected)
        .enumerate()
    {
        assert!(component.satisfies(w));
        assert_eq!(component.evaluate_outputs(w), [output]);
        if records[j].inputs == program::Target::inputs() {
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
            // The mask follows the two 64-bit inputs in this component.
            let mut bad = w.to_vec();
            bad[2] ^= 1;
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
    witness::wg1(&mut (), &[1, 64], &mut [0]);
}
