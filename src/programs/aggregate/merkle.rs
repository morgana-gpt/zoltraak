//! One authenticated tree per WHIR level. A node hashes its ordered children
//! and passes its authentication to each queried subtree. Repeated row indices
//! share a leaf through a binary fork. Every edge strictly increases rank.
#[cfg(feature = "prover")]
use super::field::Kernel;
#[cfg(feature = "prover")]
use super::partition;
use super::{
    field::{Assembly, Builder, Definition, Expr, fields, port, wires},
    tiling,
};
use crate::description::WordSource::Constant as C;
#[cfg(feature = "prover")]
use crate::programs::ranges::SHORT_HASH;

const BASE: usize = tiling::END;
const EXT: usize = BASE + 1;
pub(super) const LEFT: usize = EXT + 1;
const FORK: usize = LEFT + 3;
pub(super) const END: usize = FORK + 1;
pub(super) const AUTH: u64 = u64::from_le_bytes(*b"RCSmauth");
pub(super) const QUERY: u64 = u64::from_le_bytes(*b"RCSqry01");
pub(super) const VALUE: u64 = u64::from_le_bytes(*b"RCSqval1");
const CHILD_BITS: u8 = 32;
const LEVEL_BITS: u8 = 3;
const POSITION_SHIFT: u8 = CHILD_BITS + LEVEL_BITS;

/// Both two-digest Merkle hashes and XMSS short hashes have zero capacity
/// lanes and a sparse rate block. Group whole permutation calls into dyadic
/// blocks so their zero lanes can be omitted from the commitment. Public
/// counts determine the layout. The call bus permits any matching row order.
#[cfg(feature = "prover")]
pub(super) fn group_hash_inputs(
    frames: &mut [Vec<impl std::ops::Deref<Target = [u64]>>],
) -> crate::Result<Option<crate::verifier::prover::KeccakInputBlocks>> {
    let branches: usize = frames[LEFT..FORK].iter().map(Vec::len).sum();
    let short = if super::DIRECT {
        0
    } else {
        frames[SHORT_HASH].len()
    };
    let mut sparse = branches + short;
    let lanes: &'static [(usize, usize)] = if short == 0 {
        &[(0, 9), (16, 17)]
    } else {
        &[(0, 11), (16, 17)]
    };
    let rows = &mut frames[partition::PERM];
    let n = rows.len();
    let mut selected = 0;
    let mut blocks = n;
    while blocks != 0 {
        let size = 1 << blocks.ilog2();
        blocks -= size;
        if size <= sparse {
            selected += size;
            sparse -= size;
        }
    }
    if selected == 0 {
        return Ok(None);
    }
    let fits = |r: &[u64]| {
        r.len() == 50
            && r[25 + lanes[0].1..25 + 16]
                .iter()
                .chain(&r[25 + 17..])
                .all(|&v| v == 0)
    };
    // The highest bit on which i and n differ is this block's free width.
    let chosen = |i: usize| selected & (1 << (n ^ i).ilog2()) != 0;
    let mut donors = (0..n).filter(|&i| !chosen(i));
    for i in (0..n).filter(|&i| chosen(i)) {
        if !fits(&rows[i]) {
            let j = donors
                .find(|&j| fits(&rows[j]))
                .ok_or(crate::Error::Statement("missing sparse Keccak inputs"))?;
            rows.swap(i, j);
        }
    }
    Ok(Some(crate::verifier::prover::KeccakInputBlocks {
        instances: selected,
        lanes,
    }))
}

fn query(first: bool) -> Definition {
    let folds = if first {
        leanvm_verifier::INITIAL_FOLDING_FACTOR
    } else {
        leanvm_verifier::SUBSEQUENT_FOLDING_FACTOR
    };
    // child, level, ordinal, sampled index, block length, alpha/beta pairs
    let n = 5 + 4 * folds;
    let mut b = Builder::new(n + 1, 0);
    let w = wires(0, n);
    let rank = wires(n, 1);
    b.right.push(port(QUERY, &[&[C(u64::from(!first))], &w]));
    let raw = b.advice((1 << folds) * if first { 1 } else { 2 });
    let digest = b.hash(&raw);
    let pos = b.base(Expr::word(&w[3]).add(&Expr::word(&w[4])));
    b.right.push(port(AUTH, &[&w[..2], &[pos], &rank, &digest]));
    let mut r = if first {
        raw.iter().rev().map(Expr::word).collect()
    } else {
        fields(&raw)
    };
    for ab in w[5..].chunks_exact(4) {
        let scale = b
            .mul(Expr::pair(&ab[2..]), Expr::word(&w[3]))
            .add(&Expr::pair(&ab[..2]));
        r = r
            .chunks_exact(2)
            .map(|p| b.mul(scale.clone(), p[0].clone()).add(&p[1]))
            .collect();
    }
    let value = b.field(r.pop().unwrap());
    b.left.push(port(VALUE, &[&w[..4], &value]));
    b.finish(None, vec![])
}

// A strictly increasing rank excludes disconnected authentication paths.
fn ranks(
    b: &mut Builder,
    stamp: &crate::description::WordSource,
) -> [crate::description::WordSource; 2] {
    let rank = b.slice(stamp, 0, 63);
    let next = b.shifted(&rank, 1, 1);
    [rank, next]
}

fn branch(children: usize) -> Definition {
    let mut b = Builder::new(10, 4);
    let w = wires(0, 10);
    let prefix = [
        b.slice(&w[0], 0, CHILD_BITS as usize),
        b.slice(&w[0], CHILD_BITS as usize, LEVEL_BITS as usize),
    ];
    let parent = b.slice(&w[0], POSITION_SHIFT as usize, 64 - POSITION_SHIFT as usize);
    let [rank, next] = ranks(&mut b, &w[1]);
    let hash = b.hash(&w[2..]);
    b.right
        .push(port(AUTH, &[&prefix, &[parent.clone(), rank], &hash]));
    for (j, digest) in w[2..].chunks_exact(4).enumerate() {
        if children & (1 << j) != 0 {
            let pos = b.shifted(&parent, 1, j as u64);
            b.left
                .push(port(AUTH, &[&prefix, &[pos, next.clone()], digest]));
        }
    }
    b.finish(None, hash)
}

fn fork() -> Definition {
    let mut b = Builder::new(8, 0);
    let w = wires(0, 8);
    let [rank, next] = ranks(&mut b, &w[3]);
    b.right.push(port(AUTH, &[&w[..3], &[rank], &w[4..]]));
    let child = port(AUTH, &[&w[..3], &[next], &w[4..]]);
    b.left.extend([child.clone(), child]);
    b.finish(None, vec![])
}

pub(super) struct Rows {
    #[cfg(feature = "prover")]
    rows: [Kernel; 2],
    #[cfg(feature = "prover")]
    branches: [Kernel; 3],
    #[cfg(feature = "prover")]
    fork: Kernel,
}

impl Rows {
    pub fn build(p: &mut Assembly) -> Self {
        assert_eq!(p.len(), BASE);
        let rows = [true, false].map(|first| {
            p.add(
                if first {
                    "merkle.base"
                } else {
                    "merkle.extension"
                },
                query(first),
            )
        });
        let branches = [("merkle.left", 1), ("merkle.right", 2), ("merkle.both", 3)]
            .map(|(name, mask)| p.add(name, branch(mask)));
        let fork = p.add("merkle.fork", fork());
        #[cfg(not(feature = "prover"))]
        let _ = (rows, branches, fork);
        Self {
            #[cfg(feature = "prover")]
            rows,
            #[cfg(feature = "prover")]
            branches,
            #[cfg(feature = "prover")]
            fork,
        }
    }
}

#[cfg(feature = "prover")]
#[path = "merkle/witness.rs"]
mod witness;

#[cfg(all(test, feature = "prover"))]
mod tests {
    use super::*;
    use crate::dsl::build::Image;

    #[test]
    fn compact_hash_blocks_follow_public_counts_and_preserve_whole_calls() {
        let mut frames = vec![vec![]; END];
        frames[LEFT] = vec![vec![]; 5];
        let mut calls = vec![vec![0; 50]; 15];
        for (i, r) in calls.iter_mut().enumerate() {
            r[0] = i as u64;
            r[25 + 11] = u64::from(i >= 6);
        }
        frames[partition::PERM] = calls.clone();
        let blocks = group_hash_inputs(&mut frames).unwrap().unwrap();
        assert_eq!(blocks.instances, 4 + 1);
        let rows = &mut frames[partition::PERM];
        for i in [8, 9, 10, 11, 14] {
            assert_eq!(rows[i][25 + 11], 0);
        }
        rows.sort_by_key(|r| r[0]);
        assert_eq!(*rows, calls);
        rows[4][25 + 11] = 1;
        rows[5][25 + 11] = 1;
        assert!(group_hash_inputs(&mut frames).is_err());

        if super::super::DIRECT {
            return;
        }
        // XMSS additionally uses lanes 9 and 10. In a mixed node those
        // words must survive grouping, including in calls moved into a block.
        frames[LEFT].truncate(2);
        frames[SHORT_HASH] = vec![vec![]; 3];
        let rows = &mut frames[partition::PERM];
        for r in &mut rows[..5] {
            r[25 + 10] = 1;
            r[25 + 11] = 0;
        }
        let expected = rows.clone();
        let blocks = group_hash_inputs(&mut frames).unwrap().unwrap();
        assert_eq!(blocks.instances, 5);
        assert_eq!(blocks.lanes, &[(0, 11), (16, 17)]);
        let rows = &mut frames[partition::PERM];
        assert!([8, 9, 10, 11, 14].iter().all(|&i| rows[i][25 + 11] == 0));
        rows.sort_by_key(|r| r[0]);
        let mut expected = expected;
        expected.sort_by_key(|r| r[0]);
        assert_eq!(*rows, expected);
    }

    #[test]
    fn repeated_row_authentication_strictly_increases_rank_even_at_the_word_boundary() {
        let mut assembly = Assembly::default();
        let kernel = assembly.add("merkle.fork", fork());
        let program = assembly.finish();
        let declaration = program.components[1].declaration();
        for stamp in [0, 1, 31, u64::MAX / 2, 1 << 63, u64::MAX] {
            let (frame, _) = kernel
                .run(&[7, 3, 9, stamp, 1, 2, 3, 4], &[], |_, _| unreachable!())
                .unwrap();
            let mut rows = [vec![]];
            frame.emit(0, &mut rows);
            let from = declaration.evaluate(Image::Right, &rows[0][0]);
            assert_eq!(from, [AUTH, 7, 3, 9, stamp & (u64::MAX >> 1), 1, 2, 3, 4]);
            let mut expected = from.clone();
            expected[4] = 2 * from[4] + 1;
            assert!(expected[4] > from[4]);
            assert_eq!(
                declaration.evaluate(Image::Left, &rows[0][0]),
                expected.repeat(2)
            );
        }
    }
}
