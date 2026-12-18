//! RS64 reduction of dense word-wise Boolean conjunctions.
//!
//! The 64 low coordinates are the bits WITHIN a word; the high coordinates
//! index word invocations. Original words are therefore already RS64 packs.
//! The existing Boolean message and fold kernels require no N-by-64 transpose.
//!
//! This local protocol returns three word functionals. It is a conditional
//! reduction: the caller must bind the public layout and authenticate their
//! sum against the committed word image, after the universal matrix adjoint.
//! No acceptance result is returned without that caller obligation.
use super::bit_bridge::{self, RingMap, WordFunctional};
use crate::error::ErrorType;
use crate::transcript::{dot, eq_eval, grinding_bits, poly_eval};
use crate::verifier::rs64;
use crate::{E, Error, ErrorPath, Result};

const LABEL: u64 = u64::from_le_bytes(*b"AND64v01");
const MAX_WORDS: usize = 1 << 24;

/// Sum of the three image functionals, with input scales inside Phi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndWordClaims {
    pub count: usize,
    pub target: E,
    /// Ports are a, b and c, in that order.
    pub ports: [WordFunctional; 3],
}

impl AndWordClaims {
    /// Reference evaluation only. This does not authenticate the port words.
    pub fn evaluate_ports(&self, ports: [&[u64]; 3]) -> Result<E> {
        if ports.iter().any(|p| p.len() != self.count) {
            return Err(invalid("AND word-functional port length mismatch"));
        }
        let mut out = E::ZERO;
        for (functional, words) in self.ports.iter().zip(ports) {
            out += functional
                .evaluate_words(words)
                .map_err(|_| invalid("AND word-functional domain mismatch"))?;
        }
        Ok(out)
    }
}

pub(crate) fn dimensions(count: usize) -> Result<(usize, usize)> {
    if count == 0 || count > MAX_WORDS {
        return Err(invalid("AND word count outside experimental limits"));
    }
    let bits = count.next_power_of_two().ilog2() as usize;
    Ok((bits, bits.min(rs64::INNER)))
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Statement, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

fn claims(
    count: usize,
    point: Vec<E>,
    slices: &[E; 64],
    scales: [E; 3],
    map: RingMap,
) -> Result<AndWordClaims> {
    let mut functionals = Vec::with_capacity(3);
    for scale in scales {
        functionals.push(
            map.word_functional(point.clone(), scale)
                .map_err(|_| invalid("AND bridge geometry mismatch"))?,
        );
    }
    Ok(AndWordClaims {
        count,
        target: map.target(slices),
        ports: functionals.try_into().unwrap(),
    })
}

/// Read and verify the local RS64 arithmetic reduction from the shared
/// transcript. The returned word claim must still be authenticated.
pub fn read(
    count: usize,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<AndWordClaims> {
    let frontier = read_arithmetic(count, E::new(LABEL, count as u64), transcript)?;
    let scales: [E; 3] = transcript.samples(3).try_into().unwrap();
    let slices: [E; 64] = transcript.next_scalars(64)?.try_into().unwrap();
    // Direct normalization: all 64 slices are sent and checked at once. The
    // later ring switch binds them, so six extra low-bit rounds are unnecessary.
    if dot(&frontier.mu, &slices) != dot(&scales, &frontier.terminal) {
        return Err(rejected("AND direct slice normalization mismatch"));
    }
    let map = bit_bridge::read_map(transcript)?;
    claims(count, frontier.point, &slices, scales, map)
}

/// Conditional RS64 frontier before its caller-specific word normalization.
/// Both AND and addition use this arithmetic reduction on packed bit words.
pub(crate) struct ArithmeticClaim {
    pub point: Vec<E>,
    pub mu: [E; 64],
    pub terminal: [E; 3],
}

pub(crate) fn read_arithmetic(
    count: usize,
    header: E,
    transcript: &mut leanvm_verifier::transcript::Transcript<'_>,
) -> Result<ArithmeticClaim> {
    let (bits, fixed) = dimensions(count)?;
    if transcript.next_scalar()? != header {
        return Err(rejected("AND local protocol header mismatch"));
    }
    transcript.grind_check(grinding_bits((bits - fixed) as u128))?;
    let query = transcript.samples(bits - fixed);
    let message = transcript.next_scalars(64)?;
    transcript.grind_check(grinding_bits(rs64::PRODUCT_DEGREE))?;
    let zeta = transcript.sample();
    let mu = rs64::weights(zeta);
    let mut value = rs64::evaluate(&message, zeta);
    let mut point = Vec::with_capacity(bits);
    for _ in 0..bits {
        let polynomial = transcript.sumcheck_round_poly(4, value, None)?;
        let r = transcript.sample();
        value = poly_eval(&polynomial, r);
        point.push(r);
    }
    let terminal: [E; 3] = transcript.next_scalars(3)?.try_into().unwrap();
    let fixed_weight = point[..fixed]
        .iter()
        .enumerate()
        .fold(E::ONE, |weight, (i, &r)| {
            weight * (E::ONE + r * (E::ONE + rs64::inner()[1 << i]))
        });
    let weight = fixed_weight * eq_eval(&query, &point[fixed..]);
    if value != weight * (terminal[0] * terminal[1] + terminal[2]) {
        return Err(rejected("AND RS64 terminal product mismatch"));
    }
    Ok(ArithmeticClaim {
        point,
        mu,
        terminal,
    })
}

/// Write the local reduction into a shared transcript, then return the
/// functionals to be transposed through the public word transport.
#[cfg(feature = "prover")]
pub fn prove(
    ports: [&[u64]; 3],
    transcript: &mut primitives::transcript::ProverState,
) -> Result<AndWordClaims> {
    use crate::verifier::prover::{native, scalar};
    let count = ports[0].len();
    let frontier = prove_arithmetic(ports, E::new(LABEL, count as u64), transcript)?;
    let scales = std::array::from_fn::<_, 3, _>(|_| scalar(transcript.sample()));
    let slices = weighted_slices(&ports, &scales, &frontier.point)?;
    transcript.add_scalars(&slices.map(native));
    let map = bit_bridge::sample_map(transcript);
    claims(count, frontier.point, &slices, scales, map)
}

#[cfg(feature = "prover")]
pub(crate) fn prove_arithmetic(
    ports: [&[u64]; 3],
    header: E,
    transcript: &mut primitives::transcript::ProverState,
) -> Result<ArithmeticClaim> {
    let _arithmetic_span = tracing::info_span!("Word Boolean RS64 arithmetic").entered();
    use crate::verifier::prover::{native, rs64 as kernels, scalar};
    use primitives::field::F128;
    use primitives::multilinear::eq_table;

    let count = ports[0].len();
    let (bits, fixed) = dimensions(count)?;
    if ports.iter().any(|p| p.len() != count) {
        return Err(invalid("AND input port length mismatch"));
    }
    transcript.add_scalar(native(header));
    transcript.grind(grinding_bits((bits - fixed) as u128));
    let query: Vec<F128> = (0..bits - fixed).map(|_| transcript.sample()).collect();
    let rest = eq_table(&query);
    // Each helper row has at most 128 packs. Their fixed weights start at
    // zero; the row scale supplies its global random high-pack weight. This
    // parallelizes the existing row kernels across a dense chiplet batch.
    let chunk = 1usize << fixed;
    let rows: Vec<_> = (0..count.div_ceil(chunk))
        .map(|row| {
            let start = row * chunk;
            let end = count.min(start + chunk);
            kernels::Operands {
                component: 0,
                row,
                words: ports.map(|p| &p[start..end]),
            }
        })
        .collect();
    let message = tracing::info_span!("Word AND RS64 message")
        .in_scope(|| kernels::message(&rows, &[F128::ONE], |r| rest[r.row]));
    transcript.add_scalars(&message);
    transcript.grind(grinding_bits(rs64::PRODUCT_DEGREE));
    let zeta = scalar(transcript.sample());
    let mu = rs64::weights(zeta).map(native);
    let folded = tracing::info_span!("Word AND RS64 field fold")
        .in_scope(|| kernels::fold_flat(&rows, &mu, chunk, count));
    let factors = {
        let _span = tracing::info_span!("Word cubic factor preparation").entered();
        let mut factors: Vec<[F128; 2]> = (0..fixed)
            .map(|bit| [F128::ONE, native(rs64::inner()[1usize << bit])])
            .collect();
        factors.extend(query.iter().map(|&value| [F128::ONE + value, value]));
        factors
    };
    // The RS64 polynomial reduction's running claim is generally nonzero.
    let initial = native(rs64::evaluate(
        &message.iter().copied().map(scalar).collect::<Vec<_>>(),
        zeta,
    ));
    let (point, terminal_row) = super::factored_cubic::prove(folded, factors, initial, transcript)?;
    let terminal: [F128; 3] = terminal_row[1..].try_into().unwrap();
    transcript.add_scalars(&terminal);
    Ok(ArithmeticClaim {
        point: point.into_iter().map(scalar).collect(),
        mu: mu.map(scalar),
        terminal: terminal.map(scalar),
    })
}

/// Fold original raw words with an optional port mixture. The grouping is
/// merely a parallel schedule; it does not change their word-address point.
#[cfg(feature = "prover")]
pub(crate) fn weighted_slices(ports: &[&[u64]], scales: &[E], point: &[E]) -> Result<[E; 64]> {
    use crate::verifier::prover::{native, rs64 as kernels, scalar};
    use primitives::multilinear::eq_table;
    if ports.is_empty() || ports.len() != scales.len() {
        return Err(invalid("raw slice port count mismatch"));
    }
    let count = ports[0].len();
    let (bits, _) = dimensions(count)?;
    if point.len() < bits || point.len() > 24 || ports.iter().any(|p| p.len() != count) {
        return Err(invalid("raw slice geometry mismatch"));
    }
    let fixed = point.len().min(rs64::INNER);
    let point: Vec<_> = point.iter().copied().map(native).collect();
    let low = eq_table(&point[..fixed]);
    let high = eq_table(&point[fixed..]);
    let chunk = 1usize << fixed;
    let mut rows = Vec::with_capacity(ports.len() * count.div_ceil(chunk));
    for (&port, &scale) in ports.iter().zip(scales) {
        for (i, words) in port.chunks(chunk).enumerate() {
            rows.push((native(scale) * high[i], words));
        }
    }
    Ok(
        tracing::info_span!("Word chiplet direct slice normalization")
            .in_scope(|| kernels::normalize(&rows, &low))
            .into_iter()
            .map(scalar)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    )
}

/// Shared in-place cubic product reducer for dense local word chiplets.
#[cfg(feature = "prover")]
pub(crate) fn prove_products(
    mut table: Vec<[primitives::field::F128; 4]>,
    transcript: &mut primitives::transcript::ProverState,
) -> (Vec<primitives::field::F128>, [primitives::field::F128; 4]) {
    use crate::verifier::prover::local_round_part;
    use primitives::field::F128;
    assert!(table.len().is_power_of_two());
    let mut point = Vec::with_capacity(table.len().ilog2() as usize);
    {
        let _span = tracing::info_span!("Word Boolean product sumcheck").entered();
        while table.len() > 1 {
            const CHUNK: usize = 4096;
            let polynomial = {
                let _span = if point.is_empty() {
                    tracing::info_span!("Word cubic first response").entered()
                } else {
                    tracing::info_span!("Word cubic later responses").entered()
                };
                parallel::map_reduce(
                    table.len().div_ceil(CHUNK),
                    || [F128::ZERO; 4],
                    |i| {
                        local_round_part(
                            &table[i * CHUNK..table.len().min((i + 1) * CHUNK)],
                            F128::ONE,
                        )
                    },
                    |a, b| std::array::from_fn(|i| a[i] + b[i]),
                )
            };
            transcript.add_round_poly(&polynomial, false);
            let r = transcript.sample();
            point.push(r);
            let _bind_span = tracing::info_span!("Word cubic binds").entered();
            let width = CHUNK.min(table.len());
            parallel::chunks_mut(&mut table, width, |_, rows| {
                for i in 0..rows.len() / 2 {
                    rows[i] = std::array::from_fn(|j| {
                        rows[2 * i][j] + r * (rows[2 * i][j] + rows[2 * i + 1][j])
                    });
                }
            });
            // Compact already-computed chunk prefixes in place. No fresh
            // full-sized field table is allocated for each sumcheck round.
            for i in 1..table.len().div_ceil(width) {
                table.copy_within(i * width..i * width + width / 2, i * (width / 2));
            }
            table.truncate(table.len() / 2);
        }
    }
    (point, table[0])
}
