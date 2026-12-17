//! Authenticate a transparent E-linear functional of committed K-valued words.
//!
//! A quadratic sumcheck reduces <weight, words> = target to one WORD MLE,
//! discharged by the existing WHIR commitment. No bit-slice witness or
//! ring-switched claim is created. This is the opening boundary needed after
//! transposing chiplet claims through the secondary layout and universal map;
//! it does not itself certify any chiplet relation.
use crate::{Digest, E, Error, ErrorPath, Result};

const LABEL: &[u8] = b"ZoltraaK.experimental.word-linear-opening.v1";
const MAX_WORDS: usize = 1 << 24;
// The pinned stacked PCS samples this compatibility map even with no rings.
// These are transcript scalars, not bit coordinates or bit-slice openings.
const PCS_RESERVED_MAP_SCALARS: usize = 16;

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}

fn parameters(weights: &[E]) -> Result<(usize, usize, Digest)> {
    if weights.is_empty() || weights.len() > MAX_WORDS {
        return Err(invalid("word-opening size outside experimental limits"));
    }
    let log_words = weights.len().next_power_of_two().ilog2() as usize;
    let stack_log = log_words.max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let lanes = weights.len().div_ceil(lane_words);
    Ok((stack_log, lanes, Digest(keccak256::hash(LABEL))))
}

fn public_digest(domain: Digest, weights: &[E], target: E) -> Digest {
    let mut bytes = Vec::with_capacity(56 + 16 * weights.len());
    bytes.extend_from_slice(&domain.0);
    bytes.extend_from_slice(&(weights.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&target.c0.to_le_bytes());
    bytes.extend_from_slice(&target.c1.to_le_bytes());
    for w in weights {
        bytes.extend_from_slice(&w.c0.to_le_bytes());
        bytes.extend_from_slice(&w.c1.to_le_bytes());
    }
    Digest(keccak256::hash(&bytes))
}

/// Full checked proof of a public linear claim. The domain binds the caller's
/// program/statement identity. False targets are rejected by the verifier.
#[cfg(feature = "prover")]
pub fn prove(domain: Digest, weights: &[E], target: E, words: &[u64]) -> Result<Vec<u8>> {
    use primitives::field::{F64, F128};
    use primitives::transcript::ProverState;
    let (log_words, lanes, iv) = parameters(weights)?;
    if words.len() != weights.len() {
        return Err(invalid("word-opening witness length mismatch"));
    }
    let n = 1usize << log_words;
    let written = lanes << (log_words - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let mut stack: Vec<F64> = words.iter().copied().map(F64).collect();
    stack.resize(written, F64::ZERO);
    let (commitment, data) = pcs::whir::commit(&stack, log_words, 1);
    let mut ps = ProverState::new(iv.words(), public_digest(domain, weights, target).words());
    ps.add_root(&commitment.root);
    let ood = pcs::ood::ood_sample(&mut ps, &stack, log_words);

    let mut a: Vec<F128> = weights
        .iter()
        .map(|x| F128::from_limbs([x.c0, x.c1]))
        .collect();
    a.resize(n, F128::ZERO);
    let mut b: Vec<F128> = words.iter().map(|&x| F128::from(F64(x))).collect();
    b.resize(n, F128::ZERO);
    let mut point = Vec::with_capacity(log_words);
    while a.len() > 1 {
        let message = crate::kernels::sumcheck::product_round(&a, &b);
        ps.add_round_poly(&message, false);
        let r = ps.sample();
        point.push(r);
        for table in [&mut a, &mut b] {
            for i in 0..table.len() / 2 {
                table[i] = table[2 * i] + r * (table[2 * i] + table[2 * i + 1]);
            }
            table.truncate(table.len() / 2);
        }
    }
    ps.add_scalar(b[0]);
    let point_claim = pcs::stack_open::StackClaim::Point {
        offset: 0,
        low_point: point,
        value: b[0],
    };
    let config = leanvm_verifier::derive_config(log_words, 1)
        .map_err(|_| invalid("unsupported word PCS configuration"))?;
    pcs::stack_open::open_batch_mixed_whir_stacked(
        &mut ps,
        log_words,
        stack,
        data,
        &config,
        &[point_claim, ood],
        &pcs::stack_open::RingSwitchOpen {
            offset: 0,
            claims: vec![],
        },
    );
    Ok(ps.into_proof())
}

/// Verify the complete word-functional proof, including OOD binding, terminal
/// matrix functional evaluation, WHIR authentication and transcript exhaustion.
pub fn verify(domain: Digest, weights: &[E], target: E, proof: &[u8]) -> bool {
    checked(domain, weights, target, proof).is_some()
}

fn checked(domain: Digest, weights: &[E], target: E, proof: &[u8]) -> Option<()> {
    let (log_words, lanes, iv) = parameters(weights).ok()?;
    let mut t =
        leanvm_verifier::transcript::Transcript::new(proof, iv, public_digest(domain, weights, target), true);
    let root = Digest::from_halves(t.next_scalar().ok()?, t.next_scalar().ok()?);
    let ood =
        leanvm_verifier::read_ood(&mut t, log_words, leanvm_verifier::OOD_GRINDING_BITS).ok()?;
    let mut claim = target;
    let mut point = Vec::with_capacity(log_words);
    for _ in 0..log_words {
        let coefficients = t.sumcheck_round_poly(3, claim, None).ok()?;
        let r = t.sample();
        claim = crate::transcript::poly_eval(&coefficients, r);
        point.push(r);
    }
    let word_value = t.next_scalar().ok()?;
    // Missing compact positions have public zero coefficients. Evaluating only
    // the live prefix avoids allocating a padded weight table in the verifier.
    let matrix_value: E = weights
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let eq = point.iter().enumerate().fold(E::ONE, |p, (b, &r)| {
                p * if i >> b & 1 == 1 { r } else { E::ONE + r }
            });
            w * eq
        })
        .sum();
    if claim != matrix_value * word_value {
        return None;
    }
    t.grind_check(leanvm_verifier::BATCH_GRINDING_BITS).ok()?;
    for _ in 0..PCS_RESERVED_MAP_SCALARS {
        t.sample();
    }
    let evaluation: leanvm_verifier::StackClaim = (
        Box::new(move |x| crate::transcript::eq_eval(&point, x)),
        word_value,
    );
    leanvm_verifier::verify_stacked_opening(&mut t, root, log_words, lanes, 1, &[evaluation, ood])
        .ok()?;
    t.finish().ok()?;
    Some(())
}
