//! Permutation boundary and radix-four product tree.
use super::sumcheck::EvaluationClaim;
use crate::{
    E, Result, Statement,
    error::require,
    transcript::{ONE, ProofTranscript, grinding_bits, multilinear_eval, poly_eval},
};

fn fingerprint(words: &[u64], gamma: &[E], beta: E) -> E {
    words
        .iter()
        .zip(gamma)
        .fold(beta, |v, (&word, &g)| v + g * E::new(word, 0))
}

/// The shape check bounds every tuple by gamma.len(). Unused high words
/// contribute zero. Each tuple, including a zero tuple, contributes one factor.
pub(super) fn boundary_products(statement: &Statement, gamma: &[E], beta: E) -> [E; 2] {
    [&statement.left, &statement.right].map(|side| {
        side.iter().fold(ONE, |product, tuple| {
            product * fingerprint(tuple, gamma, beta)
        })
    })
}

/// The donor's radix-four GKR protocol, with two separate roots.
pub fn verify_tree(
    transcript: &mut ProofTranscript,
    variables: usize,
    roots: [E; 2],
) -> Result<[EvaluationClaim; 2]> {
    let (mut point, mut values) = (Vec::new(), roots.to_vec());
    let mut remaining = variables;
    while remaining > 0 {
        let step = if remaining % 2 == 1 { 1 } else { 2 };
        let combiner = transcript.sample();
        let equalities = point.iter().copied().map(Some).collect::<Vec<_>>();
        let (x, claim) = leanvm_verifier::transcript::sumcheck(
            transcript,
            poly_eval(&values, combiner),
            (1 << step) + 1,
            &equalities,
        )?;
        let children = [
            transcript.next_scalars(1 << step)?,
            transcript.next_scalars(1 << step)?,
        ];
        let products = children
            .each_ref()
            .map(|c| c.iter().copied().fold(ONE, |v, c| v * c));
        require(claim == poly_eval(&products, combiner), "permutation GKR")?;
        transcript.grind_check(grinding_bits(
            (step << usize::from(remaining == step)) as u128,
        ))?;
        let y = transcript.samples(step);
        values = children
            .iter()
            .map(|c| multilinear_eval(c, &y))
            .collect::<std::result::Result<_, _>>()?;
        point = [y, x].concat();
        remaining -= step;
    }
    Ok(std::array::from_fn(|side| EvaluationClaim {
        point: point.clone(),
        value: values[side],
    }))
}
