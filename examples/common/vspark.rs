//! Exercise the published static declarations against the independent sparse
//! evaluator and actual WG2 buffers, including zero-width images.
mod stack;

use rcs::dsl::build::{BuiltComponent, CustomComponent, Image, Program, vspark::IMAGES};
use rcs::protocol::{self, Channel, Profile};

// Map physical WG2 bits to their verifier row and basis bit independently.
// Count tuple bits in declaration order, including all lanes in a single slot.
fn coordinates(
    c: &BuiltComponent,
    image: Image,
    tuple_words: u32,
) -> (Channel, Vec<(usize, usize)>) {
    let rows = |width| {
        (0..c.image_layout(image).bits)
            .map(|i| (i / width, i % width))
            .collect()
    };
    match image {
        Image::Boolean(i) => ([Channel::BitA, Channel::BitB, Channel::BitC][i], rows(1)),
        Image::Field(i) => ([Channel::A, Channel::B, Channel::C][i], rows(128)),
        Image::Left | Image::Right => {
            let side = usize::from(image == Image::Right);
            let stride = tuple_words.next_power_of_two() as usize;
            let mut bits = Vec::new();
            for (slot, tuple) in c.permutation[side].tuples.iter().enumerate() {
                let width = tuple.iter().map(|t| t.expression.bits()).sum::<usize>();
                bits.extend((0..width).map(|i| (slot * stride + i / 64, i % 64)));
            }
            ([Channel::Left, Channel::Right][side], bits)
        }
    }
}

fn coefficients(
    p: &protocol::Program,
    id: usize,
    channel: Channel,
) -> std::collections::BTreeMap<(usize, Option<usize>), u128> {
    let mut terms = std::collections::BTreeMap::new();
    for e in &p.tensor {
        if e.component as usize == id && e.channel == channel {
            let [a, b] = e.coefficient;
            let key = (e.row as usize, e.column.map(|i| i as usize));
            assert!(
                terms
                    .insert(key, u128::from(a) | (u128::from(b) << 64))
                    .is_none()
            );
        }
    }
    terms
}

#[test]
fn all_images_match_sparse_and_generated_writers() {
    stack::generated(check_images);
}

fn check_images() {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let generated = ::vspark::PROGRAM.load();
    let tensor = built.lower_sparse(Profile::default()).unwrap();
    let flat = built.lower_vspark_flat();
    let scoped = built.lower_vspark_scoped();
    assert_eq!(generated.stats(), ::vspark::PROGRAM.stats());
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
        if let Some(kind) = c.custom() {
            // Fixed ports have a boundary frame and no ordinary DSL images.
            assert_eq!(tensor.components[id].slots, [0, 1]);
            assert_eq!(generated.components[id].custom, c.custom());
            let words = c.frame_words();
            assert_eq!(range.stride.witness, words);
            let mut matching = records.iter().filter(|r| r.component == id);
            for j in 0..range.count {
                let record = matching.next().unwrap();
                let start = range.base.witness + j * range.stride.witness;
                let frame = &images.witness[start..start + words];
                let (first, last) = frame.split_at(words / 2);
                let (input, output) = match kind {
                    CustomComponent::Keccak => (last, first),
                    CustomComponent::Mul256 => (first, last),
                };
                assert_eq!(input, record.inputs());
                assert_eq!(output, record.advice());
            }
            assert!(matching.next().is_none());
            continue;
        }
        assert_eq!(
            tensor.components[id].slots,
            c.permutation.each_ref().map(|s| s.tuples.len() as u32)
        );
        let sparse = c.declaration();
        assert_eq!(flat.components[id].witness_bits, c.witness.bits);
        for image in IMAGES {
            let (base, stride) = match image {
                Image::Boolean(_) => (range.base.boolean, range.stride.boolean),
                Image::Field(_) => (range.base.field, range.stride.field),
                Image::Left | Image::Right => {
                    let side = usize::from(image == Image::Right);
                    (range.base.permutation[side], range.stride.permutation[side])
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
            let (channel, coords) = coordinates(c, image, tensor.tuple_words);
            let mut terms = coefficients(&tensor, id, channel);
            for (i, row) in sparse.expand(image).iter().enumerate() {
                let (r, bit) = coords[i];
                if row.constant {
                    *terms.get_mut(&(r, None)).unwrap() ^= 1 << bit;
                }
                assert_eq!(map.constant()[i / 64] >> (i % 64) & 1, row.constant as u64);
                for &j in &row.columns {
                    *terms.get_mut(&(r, Some(j))).unwrap() ^= 1 << bit;
                    columns[j][i / 64] ^= 1 << (i % 64);
                }
            }
            assert!(terms.values().all(|&x| x == 0), "{id} {image:?}");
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
                let actual = match image {
                    Image::Boolean(i) => &images.boolean[i][offset..offset + stride],
                    Image::Field(i) => &images.field[i][offset..offset + stride],
                    Image::Left | Image::Right => {
                        result.permutation_instance(id, j, usize::from(image == Image::Right))
                    }
                };
                assert_eq!(
                    generated.evaluate(id, image, w),
                    actual,
                    "{id}/{j} {image:?}"
                );
                assert_eq!(sparse.evaluate(image, w), actual, "{id}/{j} {image:?}");
                assert_eq!(
                    ::matrices::PROGRAM.evaluate(id, image, w),
                    actual,
                    "{id}/{j} {image:?}"
                );
            }
        }
    }
}
