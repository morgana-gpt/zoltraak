//! Exercise the published static declarations against the independent sparse
//! evaluator and actual WG2 buffers, including zero-width images.
use rcs::dsl::build::{Image, Program, vspark::IMAGES};

#[test]
fn all_images_match_sparse_and_generated_writers() {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let generated = witness::vspark::PROGRAM.load();
    let flat = built.lower_vspark_flat();
    let scoped = built.lower_vspark_scoped();
    assert_eq!(generated.stats(), witness::vspark::PROGRAM.stats());
    assert_eq!(generated.components.len(), built.components.len());
    let (records, _) = witness::generate();
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let images = &result.images;
    for (id, range) in result.components.iter().enumerate() {
        let c = &built.components[id];
        let sparse = c.declaration();
        assert_eq!(flat.components[id].witness_bits, c.witness.bits);
        for image in IMAGES {
            let (buffer, base, stride) = match image {
                Image::Boolean(i) => (&images.boolean[i], range.base.boolean, range.stride.boolean),
                Image::Field(i) => (&images.field[i], range.base.field, range.stride.field),
                Image::Left | Image::Right => {
                    let side = usize::from(image == Image::Right);
                    (
                        &images.permutation[side],
                        range.base.permutation[side],
                        range.stride.permutation[side],
                    )
                }
            };
            let map = generated.components[id].map(image);
            assert_eq!(
                generated.dictionary.get(map.matrix()).dimensions(),
                (c.image_layout(image).bits, c.witness.bits)
            );
            // Compare every coefficient, including components unused by this trace.
            let mut columns = generated.dictionary.expand(map.matrix());
            for reference in [&flat, &scoped] {
                let baseline = reference.components[id].map(image);
                assert_eq!(baseline.constant(), map.constant());
                assert_eq!(reference.dictionary.expand(baseline.matrix()), columns);
            }
            // Cancel the expected nonzeros, then scan whole words for extras.
            // Wide products would otherwise require a tree lookup per matrix bit.
            for (i, row) in sparse.expand(image).iter().enumerate() {
                assert_eq!(map.constant()[i / 64] >> (i % 64) & 1, row.constant as u64);
                for &j in &row.columns {
                    columns[j][i / 64] ^= 1 << (i % 64);
                }
            }
            for (j, col) in columns.iter().enumerate() {
                assert!(
                    col.iter().all(|&w| w == 0),
                    "component {id} {image:?} column {j}"
                );
            }
            for j in 0..range.count {
                let start = range.base.witness + j * range.stride.witness;
                let w = &images.witness[start..start + range.stride.witness];
                let offset = base + j * stride;
                let actual = &buffer[offset..offset + stride];
                assert_eq!(
                    generated.evaluate(id, image, w),
                    actual,
                    "{id}/{j} {image:?}"
                );
                assert_eq!(sparse.evaluate(image, w), actual, "{id}/{j} {image:?}");
                assert_eq!(
                    witness::matrices::PROGRAM.evaluate(id, image, w),
                    actual,
                    "{id}/{j} {image:?}"
                );
            }
        }
    }
}
