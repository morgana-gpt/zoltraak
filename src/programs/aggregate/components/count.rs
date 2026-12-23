fn count(l: Layout) -> Definition {
    use crate::dsl::typed::{ComponentBuilder, Word, lower_with};

    let definition = lower_with(8, |b| {
        let w = b.input_words::<8>();
        b.receive_words(shape::POPULATION, &w[..6]);
        b.receive_words(DEGREE, &[w[0], w[1], w[6], w[7]]);
        let [next] = b.add_words32([&w[1]], [&Word::constant(1)]);
        b.assert_words_unsigned([&w[2]], (MAX_Y + 1) as u8);
        let width = u8::try_from(degree_bits(l)).expect("permutation degree width");
        assert!(MAX_Y + l.slots < usize::from(width));
        let totals: [Word<'_>; 2] = std::array::from_fn(|side| {
            let slots = w[4 + side];
            b.assert_words_unsigned([&slots], (l.slots + 1) as u8);
            let mut degree = w[6 + side];
            for i in 0..=l.slots {
                let [partial] = b.mask_words([&slots.bit(i as u8)], [&w[2]]);
                // count has at most MAX_Y+1 bits, so rotation is an exact left shift.
                let [shifted] = b.rotate_words_left([&partial], i as u32);
                [degree] = b.add_words_bounded([&degree], [&shifted], width);
            }
            degree
        });
        b.send_words(DEGREE, &[w[0], next, totals[0], totals[1]]);
        b.return_words(&totals);
    })
    .expect("valid permutation count definition");
    Definition::word(None, 8, 2, definition)
}
