//! Price transitions independently of the runner's warm set and refund journal.
use rcs::dsl::build::Program;

fn price(original: [u64; 4], current: [u64; 4], new: [u64; 4], warm: bool) -> (u64, i32) {
    let mut charge = if warm { 0 } else { 2100 };
    charge += if current == new || current != original {
        100
    } else if original == [0; 4] {
        20000
    } else {
        2900
    };
    let mut refund = 0;
    if current != new {
        if original != [0; 4] {
            if current == [0; 4] {
                refund -= 4800;
            }
            if new == [0; 4] {
                refund += 4800;
            }
        }
        if new == original {
            refund += if original == [0; 4] { 19900 } else { 2800 };
        }
    }
    (charge, refund)
}

#[test]
fn cold_warm_clean_dirty_clear_restore_and_sentry() {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let id = witness::id!(program::storage);
    let index = witness::component_index(id);
    let circuit = &p.components[index];
    let values = [[0; 4], [1, 0, 0, 0], [1, 0, 0, 1], [0, 0, 0, 1 << 63]];
    for original in values {
        for current in values {
            for new in values {
                for warm in [false, true] {
                    let (charge, refund) = price(original, current, new, warm);
                    for gas in [2300, 2301] {
                        let inputs =
                            [original.as_slice(), &current, &new, &[warm.into(), gas]].concat();
                        let (records, output) = witness::wg1_at::<4>(&mut (), id, &inputs);
                        let expected = [
                            u64::from(gas <= 2300),
                            if warm { 100 } else { 2100 },
                            charge,
                            u64::from(refund as u32),
                        ];
                        assert_eq!(output, expected, "{inputs:?}");
                        let result = writer::write(writer::allocate(
                            &records,
                            1,
                            &writer::BalancedStaticScheduler,
                        ));
                        let range = &result.components[index];
                        let w =
                            &result.images.witness[range.base.witness..][..range.stride.witness];
                        assert!(circuit.satisfies(w));
                        assert_eq!(circuit.evaluate_outputs(w), expected.map(|x| Some(vec![x])));
                    }
                }
            }
        }
    }
}
