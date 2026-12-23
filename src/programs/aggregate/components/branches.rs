use crate::dsl::typed::{ComponentBuilder, Scope, Word, lower_with};
// A bit shift in the tuple map proves next = 2*rank+1 without wraparound.
// This also rules out a disconnected fork supplying its own input.
fn ranks<'scope>(b: &mut Scope<'scope>, word: Word<'scope>) -> (Word<'scope>, Word<'scope>) {
    let [rank] = b.slice_words([&word], 0, 63);
    let [twice] = b.rotate_words_left([&rank], 1);
    let [next] = b.xor_words([&twice], [&Word::constant(1)]);
    (rank, next)
}

fn branch(children: usize) -> Definition {
    let definition = lower_with(10, |b| {
        let [key, stamp] = b.input_words();
        let [child] = b.slice_words([&key], 0, CHILD_BITS);
        let [level] = b.slice_words([&key], CHILD_BITS, LEVEL_BITS);
        let [parent] = b.slice_words([&key], POSITION_SHIFT, 64 - POSITION_SHIFT);
        let (rank, next) = ranks(b, stamp);
        let digests = b.input_words::<8>();
        let mut state = [Word::constant(0); 25];
        state[..8].copy_from_slice(&digests);
        state[8] = Word::constant(1);
        state[16] = Word::constant(1 << 63);
        let hash = b.call::<25>(&Word::constant(super::partition::PERM as u64), &state);
        b.receive_words(
            AUTH,
            &[&[child, level, parent, rank][..], &hash[..4]].concat(),
        );
        let [left] = b.rotate_words_left([&parent], 1);
        for j in 0..2 {
            if children & (1 << j) != 0 {
                let [pos] = b.xor_words([&left], [&Word::constant(j as u64)]);
                b.send_words(
                    AUTH,
                    &[&[child, level, pos, next][..], &digests[4 * j..4 * j + 4]].concat(),
                );
            }
        }
        b.return_words(&hash[..4]);
    })
    .expect("valid Merkle branch definition");
    Definition::word(None, 10, 4, definition)
}

fn fork() -> Definition {
    let definition = lower_with(8, |b| {
        let w = b.input_words::<8>();
        let (rank, next) = ranks(b, w[3]);
        b.receive_words(AUTH, &[&w[..3], &[rank], &w[4..]].concat());
        let child = [&w[..3], &[next], &w[4..]].concat();
        b.send_words(AUTH, &child);
        b.send_words(AUTH, &child);
    })
    .expect("valid Merkle fork definition");
    Definition::word(None, 8, 0, definition)
}
