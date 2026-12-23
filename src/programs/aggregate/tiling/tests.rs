use super::*;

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
    let mut assembly = Assembly::default();
    let kernel = assembly.add("test", b.finish(None, packed));
    let program = assembly.finish();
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
        let (frame, _) = kernel.run(&args, &[index], |_, _| unreachable!()).unwrap();
        let mut rows = [vec![]];
        frame.emit(0, &mut rows);
        assert_eq!(
            program.components[1].satisfies(&rows[0][0]),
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
    let mut assembly = Assembly::default();
    let kernel = assembly.add("test", tile::definition(layout, tile::Kind::Bit));
    let program = assembly.finish();
    let chunks = address::chunks(layout).count();
    let inputs = 4 + chunks.div_ceil(address::PER_WORD) + 6;
    for (prev, next, valid) in [
        (0, 1, true),
        (u32::MAX - 1, u32::MAX, true),
        (7, 7, false),
        (u32::MAX, 0, false),
    ] {
        let counter = u64::from(prev) | (u64::from(next) << 32);
        let advice = [counter, 1, 0].repeat(chunks + 3);
        let (frame, _) = kernel
            .run(&vec![0; inputs], &advice, |_, _| unreachable!())
            .unwrap();
        let mut rows = [vec![]];
        frame.emit(0, &mut rows);
        assert_eq!(program.components[1].satisfies(&rows[0][0]), valid);
    }
}
