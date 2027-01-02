//! A nested BitZ transcript is seeded after WHIR commitment. Its terminal
//! binary functional is reduced to a point on the same committed bit cube.
use super::*;
use zoltraak_bitz::mul;

pub(super) fn seed(a: E, b: E) -> [u8; 32] {
    [a.c0, a.c1, b.c0, b.c1]
        .map(u64::to_le_bytes)
        .as_flattened()
        .try_into()
        .unwrap()
}

pub(super) fn batch(s: &Shape) -> Option<(usize, usize)> {
    let id = s.program.components.iter().position(|c| c.is_mul256())?;
    let live = s.statement.counts[id] as usize;
    (live != 0).then_some((id, live))
}

/// Restrict the one padded evaluation to disjoint committed subcubes.
/// A tile fixes high instance coordinates, leaving bit and lane axes free.
/// The absent suffix has value zero and needs no opening.
pub(super) fn pieces(s: &Shape, point: &[E]) -> Vec<(usize, Vec<E>, E)> {
    let (id, live) = batch(s).unwrap();
    let (bit, rest) = point.split_at(6);
    let (instances, lanes) = rest.split_at(rest.len() - 4);
    s.header
        .tiles
        .iter()
        .filter(|t| t.component as usize == id)
        .map(|t| {
            let b = t.instance_bits as usize;
            let start = shape::offset(live as u64, b) as usize;
            let scale = eq_index(&instances[b..], start >> b);
            (
                t.source_offset as usize,
                [bit, &instances[..b], lanes].concat(),
                scale,
            )
        })
        .collect()
}

fn read(t: &mut ProofTranscript, n: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for _ in 0..n {
        let x = t.next_scalar()?;
        bytes.extend(x.c0.to_le_bytes());
        bytes.extend(x.c1.to_le_bytes());
    }
    Ok(bytes)
}

#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "Verify BitZ", skip_all)
)]
pub(super) fn verify(
    t: &mut ProofTranscript,
    s: &Shape,
    recursive: bool,
) -> Result<Option<sumcheck::EvaluationClaim>> {
    let Some((_, live)) = batch(s) else {
        return Ok(None);
    };
    require(!recursive, "recursive BitZ verification unavailable")?;
    let seed = seed(t.sample(), t.sample());
    let b = live.next_power_of_two().ilog2() as usize;
    let (n, h) = mul::lengths(b);
    let proof = mul::Proof {
        narg_string: read(t, n)?,
        hints: read(t, h)?,
    };
    let q = mul::verify(&seed, b, &proof).ok_or(crate::Error::Statement("BitZ multiplication"))?;
    #[cfg(feature = "profile-verifier")]
    let _row = tracing::info_span!("Verify BitZ row opening").entered();
    let mut terminal = sumcheck::verify(
        t,
        E::new(q.value.c0, q.value.c1),
        q.row.len().ilog2() as usize,
        2,
    )?;
    let value = t.next_scalar()?;
    let w = eq_kernel(&terminal.point)
        .into_iter()
        .zip(q.row)
        .map(|(e, x)| e * E::new(x.c0, x.c1))
        .sum::<E>();
    require(terminal.value == w * value, "BitZ row opening")?;
    terminal
        .point
        .extend(q.column_point.into_iter().map(|x| E::new(x.c0, x.c1)));
    Ok(Some(sumcheck::EvaluationClaim {
        point: terminal.point,
        value,
    }))
}
