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

pub(super) struct Opening {
    pub base: usize,
    pub point: Vec<E>,
    pub value: E,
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

pub(super) fn verify(t: &mut ProofTranscript, s: &Shape, recursive: bool) -> Result<Vec<Opening>> {
    let mut out = vec![];
    for tile in &s.header.tiles {
        if !s.program.components[tile.component as usize].mul256 {
            continue;
        }
        require(!recursive, "recursive BitZ verification unavailable")?;
        let seed = seed(t.sample(), t.sample());
        let b = tile.instance_bits as usize;
        let (n, h) = mul::lengths(b);
        let proof = mul::Proof {
            narg_string: read(t, n)?,
            hints: read(t, h)?,
        };
        let q =
            mul::verify(&seed, b, &proof).ok_or(crate::Error::Statement("BitZ multiplication"))?;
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
        out.push(Opening {
            base: tile.source_offset as usize,
            point: terminal.point,
            value,
        });
    }
    Ok(out)
}
