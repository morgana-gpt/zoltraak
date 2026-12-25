use rcs::dsl::build::Program;

#[test]
fn all_opcodes_and_stack_boundaries_use_the_actual_byte() {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    for (first, dup) in [
        (witness::id!(program::dup_check), true),
        (witness::id!(program::swap_check), false),
    ] {
        let index = witness::component_index(first);
        let c = &p.components[index];
        for byte in 0..=255 {
            let expected_id = first + (byte & 15);
            assert_eq!(witness::component_index(expected_id), index);
            let valid = expected_id == byte;
            let distance = (byte & 15) as u64;
            let minimum = distance + if dup { 1 } else { 2 };
            let heights = if valid {
                vec![0, minimum - 1, minimum, 1023, 1024]
            } else {
                vec![minimum]
            };
            for height in heights {
                // Arguments use exactly the hot lane layout. The worker is
                // selected separately so a mismatched byte reaches WG2.
                let inputs = [1 << 40, 1 << 32, 3 | (height << 32), (byte as u64) << 50];
                let short = u64::from(height < minimum);
                let (records, out) = if dup {
                    let (r, out) = witness::wg1_at::<3>(&mut (), expected_id, &inputs);
                    (r, out.to_vec())
                } else {
                    let (r, out) = witness::wg1_at::<2>(&mut (), expected_id, &inputs);
                    (r, out.to_vec())
                };
                let result = writer::write(writer::allocate(
                    &records,
                    1,
                    &writer::BalancedStaticScheduler,
                ));
                let range = &result.components[index];
                let w = &result.images.witness[range.base.witness..][..range.stride.witness];
                assert_eq!(
                    c.satisfies(w),
                    valid,
                    "{first:#x} byte {byte:#x}, height {height}"
                );
                if !valid {
                    continue;
                }
                let mut expected = vec![distance, short];
                if dup {
                    expected.push(u64::from(height == 1024));
                }
                assert_eq!(out, expected);
                assert!(
                    c.evaluate_outputs(w)
                        .into_iter()
                        .eq(expected.into_iter().map(|x| Some(vec![x])))
                );
                let receipt = &c.permutation[1];
                let data = result.permutation_instance(index, 0, 1);
                assert_eq!(
                    receipt.layout.read(data, receipt.tuples[0][1].location),
                    [byte as u64]
                );
            }
        }
    }
}
