//! Turn BitZ's arbitrary row weights into an ordinary tile opening.
use super::*;
use crate::kernels::packed::BitColumnWeights;
use zoltraak_bitz::{mul, Workspace};

fn project(words: &[u64], column: &[F128]) -> Vec<F128> {
    let stride = words.len() / column.len();
    let maps: Vec<_> = column
        .chunks(64)
        .map(|weights| {
            let mut padded = [F128::ZERO; 64];
            padded[..weights.len()].copy_from_slice(weights);
            BitColumnWeights::new(&padded)
        })
        .collect();
    let mut rows = vec![F128::ZERO; 64 * stride];
    parallel::chunks_mut(&mut rows, 64 * 8, |block, dst| {
        for (j, row) in dst.as_chunks_mut::<64>().0.iter_mut().enumerate() {
            let i = block * 8 + j;
            for (map, chunk) in maps.iter().zip(words.chunks(stride * 64)) {
                let mut gathered = [0u64; 64];
                for (word, col) in gathered.iter_mut().zip(chunk.chunks_exact(stride)) {
                    *word = col[i];
                }
                for (a, b) in row.iter_mut().zip(map.fold(&gathered)) {
                    *a += b;
                }
            }
        }
    });
    rows
}

pub(super) fn prove(ps: &mut ProverState, s: &Shape, stack: &[F64]) -> Result<Vec<Vec<E>>> {
    let Some((id, live)) = bitz::batch(s) else {
        return Ok(vec![]);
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
                .ok_or(crate::Error::new(
                    crate::ErrorPath::Proving,
                    crate::ErrorType::ProofRejected,
                    "missing Mul256 words",
                ))
        })
        .collect::<Result<Vec<_>>>()?;
    let block = mul::gather(live, blocks).ok_or(crate::Error::new(
        crate::ErrorPath::Proving,
        crate::ErrorType::ProofRejected,
        "Mul256 layout",
    ))?;
    ps.add_scalar(native(bitz::VERSION_TAG));
    // Derive both seeds before either subproof, with a fixed verifier policy.
    let seeds: Vec<_> = (0..bitz::CHECKS)
        .map(|_| bitz::seed(scalar(ps.sample()), scalar(ps.sample())))
        .collect();
    let mut claims = Vec::with_capacity(bitz::CHECKS);
    for seed in seeds {
        let mut ws = Workspace::default();
        let (proof, q) = tracing::info_span!("Mul256 to binary")
            .in_scope(|| mul::prove_padded(&mut ws, &seed, &block, live))
            .ok_or(crate::Error::new(
                crate::ErrorPath::Proving,
                crate::ErrorType::ProofRejected,
                "BitZ multiplication",
            ))?;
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
        claims.push(scalars(&point));
    }
    Ok(claims)
}
