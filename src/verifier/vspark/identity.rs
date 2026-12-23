//! Commit to the final graph and how its affine images enter the tensor.
//! Equality-table sizing and the generated evaluation schedules are local.
use super::{Block, Dictionary, Window};
use crate::{Digest, verifier::key::KeyHash};

pub(super) fn digest(d: &Dictionary, windows: &[Window<'_>]) -> Digest {
    let mut hash = KeyHash::new(b"RCSvsp01");
    hash.words(&[d.entries().len() as u64]);
    for (_, m) in d.entries() {
        match m {
            Block::Binary {
                rows,
                cols,
                entries,
            } => {
                hash.words(&[0, *rows as u64, *cols as u64, entries.len() as u64]);
                for chunk in entries.chunks(4) {
                    let mut packed = 0;
                    for (i, &entry) in chunk.iter().enumerate() {
                        packed |= u64::from(entry) << (i * 16);
                    }
                    hash.words(&[packed]);
                }
            }
            Block::MulPower(k) => hash.words(&[1, u64::from(*k)]),
            Block::Sum { rows, cols, terms } => {
                hash.words(&[2, *rows as u64, *cols as u64, terms.len() as u64]);
                for t in terms {
                    hash.words(&[t.source as u64, t.target as u64, d.index(t.matrix) as u64]);
                }
            }
        }
    }

    // Each channel is a single affine map. A tuple channel can have many
    // windows into that map, so encode its root and constant only once.
    hash.words(&[windows.len() as u64]);
    for image in windows.chunk_by(|a, b| a.component == b.component && a.channel == b.channel) {
        let first = &image[0];
        hash.words(&[
            first.component as u64,
            first.channel as u64,
            first.basis as u64,
            d.index(first.map.matrix()) as u64,
            first.map.constant().len() as u64,
        ]);
        hash.words(first.map.constant());
        hash.words(&[image.len() as u64]);
        for w in image {
            assert!(
                std::ptr::eq(w.map, first.map) && w.basis == first.basis,
                "all windows in a channel must share one affine map and basis"
            );
            hash.words(&[w.range.start as u64, w.range.end as u64, w.target as u64]);
        }
    }
    hash.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vspark::{AffineMap, Term};

    fn window(map: &AffineMap) -> Window<'_> {
        Window {
            component: 2,
            channel: 6,
            basis: 6,
            map,
            range: 0..64,
            target: 0,
        }
    }

    #[test]
    fn same_map_different_description_and_affine_windows() {
        let mut d = Dictionary::default();
        let id = d.intern(Block::MulPower(0));
        let wrapped = d.intern(Block::Sum {
            rows: 64,
            cols: 64,
            terms: vec![Term {
                source: 0,
                target: 0,
                matrix: id,
            }],
        });
        let a = d.affine(id, vec![5]);
        let b = d.affine(wrapped, vec![5]);
        assert_eq!(d.expand(id), d.expand(wrapped));
        let key = digest(&d, &[window(&a)]);
        assert_ne!(key, digest(&d, &[window(&b)]));
        let changed = d.affine(id, vec![4]);
        assert_ne!(key, digest(&d, &[window(&changed)]));
        let mut w = window(&a);
        w.target = 64;
        assert_ne!(key, digest(&d, &[w]));
    }

    #[test]
    fn encoded_graph_uses_little_endian_words_and_local_indices() {
        let mut d = Dictionary::default();
        let leaf = d.intern(Block::Binary {
            rows: 64,
            cols: 64,
            entries: Box::new([0, 65, 130, 195, 260]),
        });
        let power = d.intern(Block::MulPower(7));
        let root = d.intern(Block::Sum {
            rows: 128,
            cols: 128,
            terms: vec![
                Term {
                    source: 0,
                    target: 0,
                    matrix: leaf,
                },
                Term {
                    source: 64,
                    target: 64,
                    matrix: power,
                },
            ],
        });
        let map = d.affine(root, vec![42, 99]);
        let w = [
            window(&map),
            Window {
                range: 64..128,
                target: 128,
                ..window(&map)
            },
        ];
        // An independent encoding a recursive verifier could absorb word by word.
        let mut bytes = b"RCSvsp01".to_vec();
        let mut words = |data: &[u64]| {
            bytes.extend(data.iter().flat_map(|w| w.to_le_bytes()));
        };
        words(&[3]);
        words(&[0, 64, 64, 5, 0x00c3_0082_0041_0000, 260]);
        words(&[1, 7]);
        words(&[2, 128, 128, 2, 0, 0, 0, 64, 64, 1]);
        words(&[2, 2, 6, 6, 2, 2, 42, 99]);
        words(&[2, 0, 64, 0, 64, 128, 128]);
        assert_eq!(digest(&d, &w), Digest(keccak256::hash(&bytes)));
    }
}
