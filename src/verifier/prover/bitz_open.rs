//! Turn BitZ's arbitrary row weights into an ordinary tile opening.
use super::*;
use crate::kernels::packed::BitColumnWeights;
use zoltraak_bitz::{Workspace, mul};

fn project(words: &[u64], column: &[F128]) -> Vec<F128> {
    // Read sixteen adjacent words on each visit to a column. Wider maps
    // halve the number of partial sums once there are at least four
    // independent maps to build in parallel.
    const ROWS: usize = 16;
    let width = if column.len() >= 4 * 128 { 128 } else { 64 };
    let stride = words.len() / column.len();
    let mut rows = vec![F128::ZERO; 64 * stride];
    // Both axes are powers of two. For tiny matrices the entire direct
    // sum costs less than building a single column lookup table.
    if !stride.is_multiple_of(ROWS) || !column.len().is_multiple_of(width) {
        for (&weight, col) in column.iter().zip(words.chunks_exact(stride)) {
            for (&word, row) in col.iter().zip(rows.as_chunks_mut::<64>().0) {
                let mut bits = word;
                while bits != 0 {
                    row[bits.trailing_zeros() as usize] += weight;
                    bits &= bits - 1;
                }
            }
        }
        return rows;
    }
    let maps = parallel::map_collect(column.len() / width, |i| {
        let first = width * i;
        let chunk = &words[first * stride..][..width * stride];
        // Padding or unused high limbs can cover whole column groups.
        if chunk.iter().all(|&w| w == 0) {
            return None;
        }
        let map = BitColumnWeights::new(&column[first..][..width]);
        Some((chunk, map))
    });
    parallel::chunks_mut(&mut rows, 64 * ROWS, |block, dst| {
        let mut gathered = [[0u64; 128]; ROWS];
        for (chunk, map) in maps.iter().flatten() {
            for (j, col) in chunk.chunks_exact(stride).enumerate() {
                let src = col[block * ROWS..].first_chunk::<ROWS>().unwrap();
                for (row, &word) in gathered.iter_mut().zip(src) {
                    row[j] = word;
                }
            }
            // The same input under this map contributes the same 64 sums.
            let mut previous = None;
            let mut sums = [F128::ZERO; 64];
            for (row, words) in dst.as_chunks_mut::<64>().0.iter_mut().zip(&gathered) {
                let input = &words[..width];
                if previous != Some(input) {
                    if input.iter().all(|&w| w == 0) {
                        continue;
                    }
                    sums = if width == 64 {
                        map.fold_words::<8>(input)
                    } else {
                        map.fold_words::<16>(input)
                    };
                    previous = Some(input);
                }
                for (a, &b) in row.iter_mut().zip(&sums) {
                    *a += b;
                }
            }
        }
    });
    rows
}

pub(super) fn prove(
    ps: &mut ProverState,
    s: &Shape,
    stack: &[F64],
    workspace: Option<&mut Workspace>,
) -> Result<Option<Vec<E>>> {
    let Some((id, live)) = bitz::batch(s) else {
        return Ok(None);
    };
    let words: &[u64] = primitives::cast_slice(stack);
    let blocks = s
        .header
        .tiles
        .iter()
        .filter(|t| t.component as usize == id)
        .map(|tile| {
            let start = tile.source_offset as usize / 64;
            words
                .get(start..start + (16 << tile.instance_bits))
                .ok_or(crate::Error::Statement("missing Mul256 words"))
        })
        .collect::<Result<Vec<_>>>()?;
    let block = mul::gather(live, blocks).ok_or(crate::Error::Statement("Mul256 layout"))?;
    let seed = bitz::seed(scalar(ps.sample()), scalar(ps.sample()));
    let mut local = Workspace::default();
    let ws = workspace.unwrap_or(&mut local);
    let (proof, q) = tracing::info_span!("Mul256 to binary", live, padded = block.len() / 16)
        .in_scope(|| mul::prove_padded(ws, &seed, &block, live))
        .ok_or(crate::Error::Statement("BitZ multiplication"))?;
    for bytes in [&proof.narg_string, &proof.hints] {
        for chunk in bytes.as_chunks::<16>().0 {
            let [lo, hi] = chunk.as_chunks::<8>().0 else {
                unreachable!()
            };
            ps.add_scalar(F128::new(u64::from_le_bytes(*lo), u64::from_le_bytes(*hi)));
        }
    }
    let projected = project(&block, &q.column);
    let (mut point, _, value) = poly::product(ps, q.row, projected);
    ps.add_scalar(value);
    point.extend(q.column_point);
    Ok(Some(scalars(&point)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_matches_each_bit_across_padding_and_map_boundaries() {
        // Include tiny matrices, both column widths and multiple row blocks.
        for (stride, columns) in [
            (1usize, 16usize),
            (8, 64),
            (16, 64),
            (32, 128),
            (64, 256),
            (256, 512),
        ] {
            let n = stride * columns / 16;
            let weights: Vec<_> = (0..columns as u64)
                .map(|i| F128::new(i + 17, (i + 1).wrapping_mul(0x9379ab7de4752fc1)))
                .collect();
            for live in [n / 2 + 1, n.saturating_sub(1), n] {
                let mut words = vec![0; n * 16];
                for (lane, col) in words.chunks_exact_mut(n).enumerate() {
                    // Leave entire groups zero. Exercise equal rows separated
                    // by a zero row, and vary the rest across columns.
                    if (4..8).contains(&lane) {
                        continue;
                    }
                    for (i, w) in col[..live].iter_mut().enumerate() {
                        let j = match i % 8 {
                            0 | 1 | 3 => i & !7,
                            2 => continue,
                            _ => i,
                        };
                        let id = (1 + lane * n + j) as u64;
                        *w = id.wrapping_mul(0x9e3779b97f4a7c15);
                    }
                }
                let got = project(&words, &weights);
                assert_eq!(got.len(), stride * 64);
                for (i, &value) in got.iter().enumerate() {
                    let expected: F128 = words
                        .chunks_exact(stride)
                        .zip(&weights)
                        .filter(|(col, _)| col[i / 64] >> (i % 64) & 1 != 0)
                        .map(|(_, &weight)| weight)
                        .sum();
                    assert_eq!(value, expected, "columns={columns} live={live} bit={i}");
                }
            }
        }
    }
}
