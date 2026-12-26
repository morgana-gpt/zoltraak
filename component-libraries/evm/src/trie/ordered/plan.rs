//! WG1 proposes a tree for the execution-ordered leaves. Every prefix,
//! reference and split is independently checked by the consuming walk.
use crate::{EvmState, Word};
use rcs::dsl::build::{U, advice};

#[derive(Clone, Copy)]
struct Entry {
    key: u64,
    index: u32,
    bytes: Word,
    len: u16,
}

enum Step {
    Empty,
    Leaf(Entry),
    Branch(u64, u8),
}

#[derive(Default)]
pub(crate) struct Pending {
    origin: [usize; 3],
    items: [Vec<Entry>; 3],
    walk: Vec<Step>,
}

impl Pending {
    // Signed transactions append indexed leaves. Only the serial postlude
    // prepares and consumes the full lists.
    pub(crate) fn for_replay(&self) -> Self {
        assert!(self.walk.is_empty());
        Self {
            origin: std::array::from_fn(|i| self.origin[i] + self.items[i].len()),
            ..Default::default()
        }
    }
}

// Lexicographic order of the big-endian RLP key, with the first byte high.
fn key(index: u32) -> u64 {
    match index {
        0 => 0x80 << 56,
        1..=127 => (index as u64) << 56,
        _ => {
            let bytes = 4 - index.leading_zeros() / 8;
            ((0x80 + u64::from(bytes)) << 56) | ((index as u64) << (56 - 8 * bytes))
        }
    }
}

fn shared(a: u64, b: u64) -> u8 {
    ((a ^ b).leading_zeros() / 4) as u8
}

// The only nonnumeric transition is 127, 0, 128 (truncated for short lists).
fn start(index: u32, count: u32) -> u8 {
    if count <= 1 {
        return 0;
    }
    let last = count - 1;
    let mut depth = 0;
    let mut consider = |other| {
        depth = depth.max(shared(key(index), key(other)) + 1);
    };
    if index == 0 {
        consider(last.min(127));
        if last >= 128 {
            consider(128)
        }
    } else {
        if index == 128 {
            consider(0)
        } else if index > 1 {
            consider(index - 1)
        }
        if index == last.min(127) {
            consider(0)
        } else if index < last {
            consider(index + 1)
        }
    }
    depth
}

#[advice(ordered)]
pub fn path_start<S: EvmState>(_: &mut S, index: u32, count: u32) -> U<7> {
    U::from_words([start(index, count).into()])
}

#[advice(ordered)]
pub fn record<S: EvmState>(s: &mut S, tree: u8, index: u32, bytes: U<256>, len: u16) {
    let pending = &mut s.evm().ordered;
    let items = &mut pending.items[tree as usize];
    assert_eq!(pending.origin[tree as usize] + items.len(), index as usize);
    items.push(Entry {
        key: key(index),
        index,
        bytes: bytes.words(),
        len,
    });
}

fn schedule(items: &[Entry], out: &mut Vec<Step>) {
    match items {
        [] => out.push(Step::Empty),
        [entry] => out.push(Step::Leaf(*entry)),
        many => {
            let key = many[0].key;
            let depth = shared(key, many.last().unwrap().key);
            let mut rest = many;
            for digit in (0..16).rev() {
                let i = rest.partition_point(|e| (e.key >> (60 - 4 * depth)) & 15 < digit);
                schedule(&rest[i..], out);
                rest = &rest[..i];
            }
            out.push(Step::Branch(key, depth));
        }
    }
}

#[advice(ordered)]
pub fn prepare<S: EvmState>(s: &mut S, tree: u8) {
    let Pending {
        origin,
        items,
        walk,
    } = &mut s.evm().ordered;
    assert_eq!(origin[tree as usize], 0, "partial ordered trie");
    assert!(walk.is_empty());
    let mut entries = std::mem::take(&mut items[tree as usize]);
    entries.sort_unstable_by_key(|e| e.key);
    schedule(&entries, walk);
}

#[advice(ordered)]
pub fn kind<S: EvmState>(s: &mut S) -> U<2> {
    let steps = &mut s.evm().ordered.walk;
    U::from_words([match steps.last().unwrap() {
        Step::Empty => {
            steps.pop();
            0
        }
        Step::Leaf(_) => 1,
        Step::Branch(_, _) => 2,
    }])
}

#[advice(ordered)]
pub fn reference<S: EvmState>(s: &mut S) -> (u32, U<256>, u16) {
    let Some(Step::Leaf(e)) = s.evm().ordered.walk.pop() else {
        unreachable!()
    };
    (e.index, U::from_words(e.bytes), e.len)
}

#[advice(ordered)]
pub fn split_at<S: EvmState>(s: &mut S) -> (u64, U<7>) {
    let Some(Step::Branch(key, depth)) = s.evm().ordered.walk.pop() else {
        unreachable!()
    };
    (key, U::from_words([depth.into()]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaf_starts_match_tree_around_rlp_boundaries() {
        fn visit(items: &[Entry], depth: u8, count: u32) {
            if items.len() == 1 {
                assert_eq!(depth, start(items[0].index, count));
            } else if !items.is_empty() {
                let shared = shared(items[0].key, items.last().unwrap().key);
                let digit = |e: &Entry| e.key >> (60 - 4 * shared) & 15;
                for subtree in items.chunk_by(|x, y| digit(x) == digit(y)) {
                    visit(subtree, shared + 1, count);
                }
            }
        }
        for count in [
            0, 1, 2, 15, 16, 17, 127, 128, 129, 130, 255, 256, 257, 65535, 65536, 65537,
        ] {
            let mut entries: Vec<_> = (0..count)
                .map(|index| Entry {
                    index,
                    key: key(index),
                    bytes: [0; 4],
                    len: 0,
                })
                .collect();
            entries.sort_unstable_by_key(|e| e.key);
            visit(&entries, 0, count);
        }
    }
}
