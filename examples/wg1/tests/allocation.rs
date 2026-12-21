use rcs::dsl::build::{Image, Program};

#[test]
fn generated_strides_cover_all_domains_and_match_final_layouts() {
    let built = program::Target::build();
    assert_eq!(writer::DOMAINS, [17, 18, 42]);
    assert_eq!(writer::C, built.components.len());
    for (component, layout) in built.components.iter().zip(writer::LAYOUTS) {
        let d = component.declaration();
        let words = |image| d.maps.get(&image).map_or(0, |map| map.bits.div_ceil(64));
        assert_eq!(layout.witness, d.witness_bits.div_ceil(64));
        for lane in 0..3 {
            assert_eq!(layout.boolean, words(Image::Boolean(lane)));
            assert_eq!(layout.field, words(Image::Field(lane)));
        }
        for (slot, domain) in writer::DOMAINS.into_iter().enumerate() {
            assert_eq!(
                layout.permutations[slot],
                [words(Image::Left(domain)), words(Image::Right(domain))]
            );
        }
    }
}

#[test]
fn allocate_after_discovery() {
    let (records, _) = witness::generate();
    let plan = writer::plan(&records);
    let mut storage = plan.allocate();
    assert_eq!(storage.witness.len(), 13);
    assert_eq!(storage.boolean.each_ref().map(|s| s.len()), [2; 3]);
    assert!(storage.field.iter().all(|s| s.is_empty()));
    assert_eq!(
        storage
            .permutations
            .each_ref()
            .map(|p| p.each_ref().map(|s| s.len())),
        [[0, 0], [0, 0], [8, 9]]
    );
    let leaf = witness::id!(wg1::leaf);
    let mut batches = plan.batches(&mut storage);
    let leaves = batches.find(|batch| batch.component == leaf).unwrap();
    assert!(batches.next().is_none());
    assert_eq!(leaves.indices, [2, 3]);
    let (a, b) = leaves.split_at(1);
    assert_eq!(a.destinations.witness.len(), 2);
    assert_eq!(b.destinations.permutations[2][1].len(), 3);
}
