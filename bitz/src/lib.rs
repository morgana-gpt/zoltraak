mod gkr;
mod matrix;
pub mod mul;

use primitives::field::F128 as E;
use transcript::{ProverState, VerifierState};

// Spongefish handles the same 16-byte encoding. Arithmetic is exclusively
// in the LeanVM tower field, never the GHASH field used by this codec.
fn challenge(x: field::F128) -> E {
    E::new(x.lo, x.hi)
}
fn send(ps: &mut ProverState, p: [E; 2]) {
    ps.prover_message(&p.map(|x| field::F128::new(x.c0, x.c1)));
}
fn pair(vs: &mut VerifierState) -> Option<[E; 2]> {
    Some(vs.prover_message::<[field::F128; 2]>().ok()?.map(challenge))
}

use common::SecurityLevel;
use primitives::multilinear::eq_table_serial;
use rayon::prelude::*;
use std::sync::OnceLock;
const SECURITY: SecurityLevel = SecurityLevel::Bits100;

// Byte comb in the RCS tower. Test the full order rather than assuming
// that upstream's GHASH generator has the same order in this basis.
fn exp(mut x: E, mut n: u128) -> E {
    let mut v = E::ONE;
    while n != 0 {
        if n & 1 != 0 {
            v *= x;
        }
        x = x.square();
        n >>= 1;
    }
    v
}

pub fn generator() -> E {
    static G: OnceLock<E> = OnceLock::new();
    *G.get_or_init(|| {
        (1..)
            .map(|i| E::new(i, 1))
            .find(|&x| {
                field::gf128::ORDER_PRIME_FACTORS
                    .iter()
                    .all(|p| exp(x, u128::MAX / p) != E::ONE)
            })
            .unwrap()
    })
}

#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "BitZ images", skip_all)
)]
fn images(values: &[u128]) -> Vec<E> {
    static COMB: OnceLock<Vec<[E; 256]>> = OnceLock::new();
    let table = COMB.get_or_init(|| {
        let mut base = generator();
        (0..16)
            .map(|_| {
                let mut cur = E::ONE;
                let row = std::array::from_fn(|_| {
                    let x = cur;
                    cur *= base;
                    x
                });
                base = cur;
                row
            })
            .collect()
    });
    let lookup = |&v: &u128| {
        let digits = v.to_le_bytes();
        let mut acc = [E::ONE; 4];
        for i in (0..16).step_by(4) {
            acc = primitives::field::mul4(
                acc,
                std::array::from_fn(|j| table[i + j][digits[i + j] as usize]),
            );
        }
        (acc[0] * acc[1]) * (acc[2] * acc[3])
    };
    if values.len() < 1024 {
        values.iter().map(lookup).collect()
    } else {
        values.par_iter().with_min_len(256).map(lookup).collect()
    }
}

#[derive(Debug, PartialEq)]
pub struct Query {
    pub row: Vec<E>,
    pub column: Vec<E>,
    pub column_point: Vec<E>,
    pub value: E,
}

#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "BitZ terminal", skip_all)
)]
fn terminal(mut point: Vec<E>, leaf: E, images: &[E]) -> Query {
    let row_point = point.split_off(point.len() - images.len().ilog2() as usize);
    let mut row = eq_table_serial(&row_point);
    for (x, g) in row.iter_mut().zip(images) {
        *x *= *g + E::ONE;
    }
    Query {
        row,
        column: eq_table_serial(&point),
        column_point: point,
        value: leaf + E::ONE,
    }
}

// Column-major, little-endian packed bits. Even the last singleton
// multiplication has 64 rows by 16 columns. No PCS-sized floor.
fn fold(bits: &[u128], weights: &[u128]) -> Vec<u128> {
    if weights.len() == 64 {
        return bytemuck::cast_slice::<u128, u64>(bits)
            .iter()
            .map(|&w| sum_word(w as u128, weights))
            .collect();
    }
    let stride = weights.len() / 128;
    let columns = bits.len() / stride;
    // Amortize a 4-bit subset-sum table over columns. A tile of 1024
    // weights keeps its table within 64 KiB even for very tall columns.
    if columns >= 128 {
        // A single tile offers no row parallelism. Share its table across
        // columns instead, including for wide matrices passed to reduce().
        const TILE: usize = 1024;
        if weights.len() <= TILE {
            let lut = subset_table(weights);
            return bits
                .par_chunks_exact(stride)
                .map(|col| sum_tile(col, &lut))
                .collect();
        }
        let words = TILE / 128;
        // Each tile contributes one partial sum per live column. Valid
        // weights bound the entire column sum, hence every partial sum.
        return weights
            .par_chunks_exact(TILE)
            .enumerate()
            .fold(
                || vec![0; columns],
                |mut sums, (tile, weights)| {
                    let lut = subset_table(weights);
                    let start = tile * words;
                    for (sum, col) in sums.iter_mut().zip(bits.chunks_exact(stride)) {
                        *sum += sum_tile(&col[start..start + words], &lut);
                    }
                    sums
                },
            )
            .reduce_with(|mut sums, rhs| {
                for (x, y) in sums.iter_mut().zip(rhs) {
                    *x += y;
                }
                sums
            })
            .unwrap();
    }
    let column = |xs: &[u128]| {
        xs.iter()
            .zip(weights.chunks_exact(128))
            .map(|(&w, b)| sum_word(w, b))
            .sum()
    };
    if bits.len() < 4096 {
        bits.chunks_exact(stride).map(column).collect()
    } else {
        bits.par_chunks_exact(stride).map(column).collect()
    }
}

fn subset_table(weights: &[u128]) -> Vec<[u128; 16]> {
    weights
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| {
            let mut t = [0; 16];
            for i in 1usize..16 {
                t[i] = t[i & (i - 1)] + w[i.trailing_zeros() as usize];
            }
            t
        })
        .collect()
}

fn sum_tile(col: &[u128], lut: &[[u128; 16]]) -> u128 {
    let mut acc = [0u128; 4];
    for (&word, tab) in col.iter().zip(lut.as_chunks::<32>().0) {
        if word == 0 {
            continue;
        }
        let mut w = word;
        for group in tab.as_chunks::<4>().0 {
            for i in 0..4 {
                acc[i] += group[i][(w & 15) as usize];
                w >>= 4;
            }
        }
    }
    acc.into_iter().sum()
}

#[inline]
fn sum_word(mut w: u128, weights: &[u128]) -> u128 {
    let mut sum = 0;
    while w != 0 {
        sum += weights[w.trailing_zeros() as usize];
        w &= w - 1;
    }
    sum
}

#[derive(Default)]
pub struct Workspace(Vec<E>);
impl Workspace {
    /// Bytes reserved for GKR scratch. Dropping the workspace releases it.
    pub fn scratch_bytes(&self) -> usize {
        self.0.capacity() * size_of::<E>()
    }

    /// The caller must bind the commitment and prime claim first, then
    /// authenticate the returned factored functional in the same commitment.
    pub fn reduce(&mut self, ps: &mut ProverState, bits: &[u128], weights: &[u128]) -> Query {
        self.reduce_prefix(ps, bits, weights, bits.len() * 128 / weights.len())
    }
    fn reduce_prefix(
        &mut self,
        ps: &mut ProverState,
        bits: &[u128],
        weights: &[u128],
        live: usize,
    ) -> Query {
        assert!(
            bits.len().is_power_of_two() && weights.len().is_power_of_two() && weights.len() >= 64
        );
        let columns = bits.len() * 128 / weights.len();
        assert!(columns >= 16);
        let mut sums = fold(&bits[..live * weights.len() / 128], weights);
        sums.resize(columns, 0);
        for x in &sums {
            ps.prover_message(&x.to_le_bytes());
        }
        let row = images(weights);
        let zeta: Vec<_> = (0..columns.ilog2())
            .map(|_| challenge(ps.verifier_message()))
            .collect();
        let matrix = matrix::BitMatrix::new(bits, weights.len().ilog2() as usize);

        let (point, value) = gkr::gpgkr_prove(ps, &zeta, matrix, &row, &mut self.0, live, SECURITY);
        terminal(point, value, &row)
    }
}
/// Range and reconstruction are mandatory before accepting the GKR root.
pub fn check(
    vs: &mut VerifierState,
    weights: &[u128],
    columns: usize,
    q: u128,
    reconstruct: impl FnOnce(&[u128]) -> bool,
) -> Option<Query> {
    let bound = (q - 1).checked_mul(weights.len() as u128)?;
    if bound == u128::MAX || weights.iter().any(|&x| x >= q) {
        return None;
    }
    let sums = (0..columns)
        .map(|_| {
            vs.prover_message::<[u8; 16]>()
                .ok()
                .map(u128::from_le_bytes)
        })
        .collect::<Option<Vec<_>>>()?;
    if sums.iter().any(|&x| x > bound) || !reconstruct(&sums) {
        return None;
    }
    let zeta: Vec<_> = (0..columns.ilog2())
        .map(|_| challenge(vs.verifier_message()))
        .collect();
    let root = images(&sums)
        .into_iter()
        .zip(eq_table_serial(&zeta))
        .map(|(a, b)| a * b)
        .sum();
    let (point, value) =
        gkr::gpgkr_verify(vs, root, &zeta, weights.len().ilog2() as usize, SECURITY)?;
    Some(terminal(point, value, &images(weights)))
}

#[test]
fn tiled_fold_matches_bit_sums() {
    // Include columns shorter than a tile and an incomplete live prefix.
    for (rows, cols) in [(128, 128), (1024, 144), (16384, 208), (32768, 144)] {
        let weights: Vec<_> = (1..=rows).map(|i| (i as u128) << 80).collect();
        let bits: Vec<_> = (0..rows * cols / 128)
            .map(|i| match i % 5 {
                0 => 0,
                1 => u128::MAX,
                2 => 1 << (i % 128),
                _ => (i as u128).wrapping_mul(0x243f6a8885a308d3_13198a2e03707344),
            })
            .collect();
        let expected: Vec<u128> = bits
            .chunks_exact(rows / 128)
            .map(|column| {
                column
                    .iter()
                    .zip(weights.as_chunks::<128>().0)
                    .map(|(&word, w)| sum_word(word, w))
                    .sum()
            })
            .collect();
        assert_eq!(fold(&bits, &weights), expected);
    }
}
