//! Two fixed, independently seeded complete BitZ reductions authenticate the
//! same committed products; both queries enter the shared WHIR opening.
use super::{
    protocol::{Scalar, Transcript},
    shape::{self, Shape},
    sumcheck, Verification,
};
use crate::{
    error::require_predicate,
    transcript::{eq_index, ProofTranscript},
    E,
};
use std::ops::ControlFlow::{Break, Continue};
use zoltraak_bitz::mul;

pub(super) const CHECKS: usize = 2;
// Native proof format marker. The verifier never reads a selectable check count.
pub(super) const VERSION_TAG: E = E::new(0x322d3635326c754d, 0x31762d6b63656863);

pub(super) fn seed(a: E, b: E) -> [u8; 32] {
    [a.c0, a.c1, b.c0, b.c1]
        .map(u64::to_le_bytes)
        .as_flattened()
        .try_into()
        .unwrap()
}

pub(super) fn batch(shape: &Shape) -> Option<(usize, usize)> {
    let id = shape
        .program
        .components
        .iter()
        .position(|component| component.mul256)?;
    let live = shape.statement.counts[id] as usize;
    (live != 0).then_some((id, live))
}

/// Restrict a padded evaluation to compact committed tiles. No absent suffix
/// needs an opening: each missing frame is the literal all-zero product.
pub(super) fn pieces<F: Scalar>(shape: &Shape, point: &[F]) -> Vec<(usize, Vec<F>, F)> {
    let (id, live) = batch(shape).unwrap();
    let (bit, rest) = point.split_at(6);
    let (instances, lanes) = rest.split_at(rest.len() - 4);
    shape
        .header
        .tiles
        .iter()
        .filter(|tile| tile.component as usize == id)
        .map(|tile| {
            let bits = tile.instance_bits as usize;
            let start = shape::offset(live as u64, bits) as usize;
            let scale = eq_index(&instances[bits..], start >> bits);
            (
                tile.source_offset as usize,
                [bit, &instances[..bits], lanes].concat(),
                scale,
            )
        })
        .collect()
}

fn read(transcript: &mut ProofTranscript, count: usize) -> Verification<Vec<u8>> {
    let mut bytes = Vec::with_capacity(16 * count);
    for _ in 0..count {
        let scalar = Transcript::next_scalar(transcript)?;
        bytes.extend(scalar.c0.to_le_bytes());
        bytes.extend(scalar.c1.to_le_bytes());
    }
    Continue(bytes)
}

pub(super) fn verify(
    transcript: &mut ProofTranscript,
    live: usize,
    recursive: bool,
) -> Verification<Vec<sumcheck::EvaluationClaim<E>>> {
    if live == 0 {
        return Continue(vec![]);
    }
    require_predicate(!recursive)?;
    require_predicate(Transcript::next_scalar(transcript)? == VERSION_TAG)?;
    // Both independent seeds are fixed before either proof is read.
    let seeds: Vec<_> = (0..CHECKS).map(|_| seed(transcript.sample(), transcript.sample())).collect();
    let mut claims = Vec::with_capacity(CHECKS);
    let bits = live.next_power_of_two().ilog2() as usize;
    let (messages, hints) = mul::lengths(bits);
    for seed in seeds {
        let proof = mul::Proof {
            narg_string: read(transcript, messages)?,
            hints: read(transcript, hints)?,
        };
        let Some(query) = mul::verify(&seed, bits, &proof) else {
            return Break(());
        };
        let mut terminal = sumcheck::verify(
            transcript,
            E::new(query.value.c0, query.value.c1),
            query.row.len().ilog2() as usize,
            2,
        )?;
        let value = Transcript::next_scalar(transcript)?;
        let weight = crate::transcript::eq_kernel(&terminal.point)
            .into_iter()
            .zip(query.row)
            .map(|(e, x)| e * E::new(x.c0, x.c1))
            .sum::<E>();
        require_predicate(terminal.value == weight * value)?;
        terminal
            .point
            .extend(query.column_point.into_iter().map(|x| E::new(x.c0, x.c1)));
        claims.push(sumcheck::EvaluationClaim {
            point: terminal.point,
            value,
        });
    }
    Continue(claims)
}
