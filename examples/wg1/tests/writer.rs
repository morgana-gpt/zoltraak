use rcs::dsl::build::{Image, Program};
use witness::Instance;

fn verify(
    records: &[Instance],
    threads: usize,
    scheduler: &impl writer::Scheduler,
) -> writer::Witness {
    let result = writer::write(writer::allocate(records, threads, scheduler));
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let mut ordinal = [0; writer::C];
    for record in records {
        let id = record.component;
        let j = ordinal[id];
        ordinal[id] += 1;
        let range = result.components[id];
        let images = &result.images;
        let start = range.base.witness + j * range.stride.witness;
        let w = &images.witness[start..start + range.stride.witness];
        let c = &built.components[id];
        assert!(c.satisfies(w));
        assert_eq!(c.evaluate_outputs(w), expected_outputs(record));
        let d = c.declaration();
        for &image in d.maps.keys() {
            let (buffer, base, stride) = match image {
                Image::Boolean(i) => (&images.boolean[i], range.base.boolean, range.stride.boolean),
                Image::Field(i) => (&images.field[i], range.base.field, range.stride.field),
                Image::Left(domain) | Image::Right(domain) => {
                    let p = writer::DOMAINS.binary_search(&domain).unwrap();
                    let side = usize::from(matches!(image, Image::Right(_)));
                    (
                        &images.permutations[p][side],
                        range.base.permutations[p][side],
                        range.stride.permutations[p][side],
                    )
                }
            };
            let offset = base + j * stride;
            let actual = &buffer[offset..offset + stride];
            assert_eq!(
                actual,
                witness::matrices::PROGRAM.evaluate(id, image, w),
                "{id}/{j} {image:?}"
            );
            assert_eq!(actual, d.evaluate(image, w), "{id}/{j} {image:?}");
        }
    }
    assert_eq!(ordinal, result.components.map(|r| r.count));
    result
}

fn expected_outputs(r: &Instance) -> Vec<Vec<u64>> {
    let v = &r.advice;
    if r.component == witness::id!(program::components::root) {
        vec![vec![v[0]], vec![v[0]], vec![v[1]]]
    } else if r.component == witness::id!(wg1::branch) {
        vec![vec![v[0] ^ v[1]]]
    } else if r.component == witness::id!(wg1::leaf) {
        vec![vec![v[0]]]
    } else if r.component == witness::id!(wg1::arithmetic) {
        vec![
            v[..2].to_vec(),
            vec![v[2]],
            vec![0],
            vec![0, r.inputs[3] << 48],
            vec![r.inputs[3] ^ 65535],
        ]
    } else {
        let x = r.inputs.iter().fold(0, |x, y| x ^ y);
        vec![vec![(x << 4).swap_bytes()]]
    }
}

#[test]
fn packed_witness_and_all_images_match_independent_evaluators() {
    let (mut records, _) = witness::generate();
    let mut state = <program::Target as Program>::State::default();
    for x in [0, 0x0123456789abcdef, u64::MAX] {
        records.extend(witness::wg1_at(
            &mut state,
            witness::id!(wg1::arithmetic),
            &[x, !x, x & 1, x & 65535],
            &mut [0; 7],
        ));
        records.extend(witness::wg1_at(
            &mut state,
            witness::id!(wg1::widths),
            &[x, x & 65535, x & 15],
            &mut [0],
        ));
    }
    drop(state);
    let result = verify(&records, 1, &writer::BalancedStaticScheduler);
    for threads in [2, 3, 4, 8, 12] {
        let parallel = verify(&records, threads, &writer::BalancedStaticScheduler);
        assert_eq!(parallel.components, result.components);
        assert_eq!(parallel.images, result.images);
    }
    // Permute discovery across components, keeping the ordinal within each.
    records.sort_by_key(|r| (r.component * 3 + 1) % writer::C);
    let shuffled = verify(&records, 4, &Custom);
    assert_eq!(shuffled.components, result.components);
    assert_eq!(shuffled.images, result.images);

    assert_eq!(
        &result.images.witness[..13],
        &[5, 5, 3, 3, 1, 5, 10, 1, 2, 10, 1, 10, 2]
    );
    for (i, record) in records
        .iter()
        .filter(|r| r.component == witness::id!(wg1::arithmetic))
        .enumerate()
    {
        let [lo, hi, y, z] = record.inputs[..] else {
            unreachable!()
        };
        let product = rcs::E::new(lo, hi) * rcs::E::new(3, 5);
        let advice = &record.advice;
        let start = 13 + 8 * i;
        assert_eq!(
            &result.images.witness[start..start + 8],
            &[
                lo,
                hi,
                product.c0,
                product.c1,
                advice[0],
                advice[1],
                z | (z << 16) | ((z ^ 65535) << 32),
                y | (advice[2] << 1)
            ]
        );
    }
}

#[test]
fn empty_and_aborted_runs_do_not_publish_partial_results() {
    assert!(
        writer::write(writer::allocate(&[], 1, &writer::BalancedStaticScheduler))
            .images
            .witness
            .is_empty()
    );
    for (inputs, advice) in [(vec![], vec![1]), (vec![1], vec![]), (vec![1], vec![1, 2])] {
        let (mut records, _) = witness::generate();
        records.push(Instance {
            component: witness::id!(wg1::leaf),
            inputs,
            advice,
        });
        assert!(
            std::panic::catch_unwind(|| writer::write(writer::allocate(
                &records,
                4,
                &writer::BalancedStaticScheduler
            )))
            .is_err()
        );
    }
    let (mut records, _) = witness::generate();
    records[0].inputs[0] |= 1 << 16;
    assert!(
        std::panic::catch_unwind(|| writer::write(writer::allocate(
            &records,
            1,
            &writer::BalancedStaticScheduler
        )))
        .is_err()
    );
}

struct Custom;
impl writer::Scheduler for Custom {
    fn distribute(
        &self,
        components: &[writer::ComponentCount],
        threads: usize,
        d: &mut writer::Distribution,
    ) {
        for c in components {
            d[c.id][threads - 1 - c.id % threads] = c.count;
        }
    }
}

#[test]
fn prepared_workers_can_be_cancelled_and_large_batches_split() {
    let records: Vec<_> = (0..1027)
        .map(|i| Instance {
            component: witness::id!(wg1::leaf),
            inputs: vec![i],
            advice: vec![!i],
        })
        .collect();
    drop(writer::allocate(
        &records,
        8,
        &writer::BalancedStaticScheduler,
    ));
    let run = |threads| {
        writer::write(writer::allocate(
            &records,
            threads,
            &writer::BalancedStaticScheduler,
        ))
    };
    let serial = run(1);
    let parallel = run(8);
    assert_eq!(serial.components, parallel.components);
    assert_eq!(serial.images, parallel.images);
}
