//! Feature-only conditional local Rs64 proof, with production arithmetic kernels.
//!
//! Unlike `axis_bench::run`, every challenge comes from a checked transcript.
//! This isolates the Boolean branch of the old common layer: native rows, bus,
//! Keccak, matrix transport and PCS are absent. Its original-ABC endpoint is
//! authenticated by the benchmark's independently evaluated, known input data.
//! It is not a standalone committed proof or a new production proof profile.
use super::*;
use crate::transcript::{dot as portable_dot, eq_eval, grinding_bits, poly_eval};
use crate::verifier::rs64 as public_rs64;
use crate::{Digest, Error, ErrorPath, Result};
use leanvm_verifier::transcript::Transcript;

const LABEL: u64 = u64::from_le_bytes(*b"QBENCH01");

fn error(message: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Verification, message)
}

/// Evaluated Boolean ABC, packed across instances exactly as the old engine.
pub struct Prepared {
    abc: AbcBits,
    count: usize,
    rows: usize,
    instance_bits: usize,
    row_bits: usize,
    pub preparation: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub instances: Vec<E>,
    pub rows: Vec<E>,
    pub scales: [E; 3],
    pub value: E,
}

impl Prepared {
    /// No validity checks are omitted: the optional relation scan is kept
    /// separate from arithmetic timing and is used for every positive fixture.
    pub fn new(layer: &Layer, frames: &[Vec<u64>], check: bool) -> Result<Self> {
        if frames.is_empty()
            || layer.left.is_empty()
            || layer.left.len() != layer.right.len()
            || layer.left.len() != layer.add.len()
        {
            return Err(error("invalid isolated Boolean fixture dimensions"));
        }
        let count = frames.len();
        let input_words = frames[0].len();
        if frames.iter().any(|row| row.len() != input_words)
            || maps(layer)
                .iter()
                .flat_map(|forms| forms.iter())
                .flat_map(|f| &f.terms)
                .any(|&column| column as usize >= input_words * 64)
        {
            return Err(error("isolated Boolean fixture source column is absent"));
        }
        let started = Instant::now();
        let input = parallel::map_collect(input_words, |word| {
            let mut planes = vec![vec![0; count.div_ceil(64)]; 64];
            for group in 0..count.div_ceil(64) {
                let mut tile = [0u64; 64];
                for (i, slot) in tile
                    .iter_mut()
                    .enumerate()
                    .take((count - 64 * group).min(64))
                {
                    *slot = frames[64 * group + i][word];
                }
                basis::transpose64(&mut tile);
                for bit in 0..64 {
                    planes[bit][group] = tile[bit];
                }
            }
            planes
        })
        .into_iter()
        .flatten()
        .collect();
        let transpose_ms = ms(started);
        let started = Instant::now();
        let abc = linear_bits(layer, &input, count);
        let affine_ms = ms(started);
        drop(input);
        let started = Instant::now();
        if check
            && (0..layer.left.len()).any(|row| {
                abc[0][row]
                    .iter()
                    .zip(&abc[1][row])
                    .zip(&abc[2][row])
                    .any(|((&a, &b), &c)| (a & b) != c)
            })
        {
            return Err(error("isolated Boolean fixture violates a row"));
        }
        let scan_ms = ms(started);
        Ok(Self {
            abc,
            count,
            rows: layer.left.len(),
            instance_bits: log(count).max(6),
            row_bits: log(layer.left.len()),
            preparation: json!({"transpose_ms":transpose_ms,"affine_ms":affine_ms,
                "relation_scan_ms":scan_ms,"relation_scanned":check,
                "packed_abc_bytes":3 * layer.left.len() * count.div_ceil(64) * 8}),
        })
    }

    fn header(&self) -> [F128; 2] {
        [
            F128::new(LABEL, self.count as u64),
            F128::new(self.rows as u64, self.row_bits as u64),
        ]
    }

    pub fn prove(&self, ps: &mut ProverState) -> Result<Endpoint> {
        let _local = tracing::info_span!("Isolated old complete Boolean reduction").entered();
        ps.add_scalars(&self.header());
        let (mu, mut point) = {
            let _arithmetic = tracing::info_span!("Isolated old Boolean RS64 arithmetic").entered();
            // Production samples the complete Boolean LocalPoint, including
            // coordinates later replaced by the fixed RS64 pack weights.
            let query = super::super::query(ps, self.instance_bits + self.row_bits);
            let (qy, qa) = query.split_at(self.instance_bits);
            let (packs, rest) = rs64::pack_weights(&qy[public_rs64::LOW..]);
            let aa = eq_table(qa);
            let rows: Vec<_> = (0..self.rows)
                .filter_map(|row| {
                    let words = self.abc.each_ref().map(|port| port[row].as_slice());
                    words
                        .iter()
                        .any(|words| words.iter().any(|&v| v != 0))
                        .then_some(rs64::Operands {
                            component: 0,
                            row,
                            words,
                        })
                })
                .collect();
            let sent = tracing::info_span!("Isolated old RS64 message")
                .in_scope(|| rs64::message(&rows, &rest, |row| aa[row.row]));
            ps.add_scalars(&sent);
            ps.grind(grinding_bits(public_rs64::PRODUCT_DEGREE));
            let zeta = scalar(ps.sample());
            let mu: Vec<_> = public_rs64::weights(zeta).into_iter().map(native).collect();
            let folded = tracing::info_span!("Isolated old RS64 field fold")
                .in_scope(|| rs64::fold(&rows, &mu));
            let data = rows
                .iter()
                .zip(folded)
                .map(|(row, values)| Row {
                    index: row.row,
                    values,
                })
                .collect();
            let mut cubic = Cubic::new(
                [self.instance_bits - 6, 0, self.row_bits, 0],
                data,
                vec![Weight {
                    scale: O,
                    axes: [packs, vec![O], aa, vec![O]],
                }],
                O,
            );
            let mut high = vec![];
            let mut rows_point = vec![];
            {
                let _rounds = tracing::info_span!("Isolated old cubic sumcheck").entered();
                for axis in 0..3 {
                    let rounds = [self.instance_bits - 6, 0, self.row_bits][axis];
                    for _ in 0..rounds {
                        let polynomial = tracing::info_span!("Isolated old cubic response")
                            .in_scope(|| cubic.message());
                        ps.add_round_poly(&polynomial, false);
                        let r = ps.sample();
                        if axis == 0 {
                            high.push(r);
                        } else {
                            rows_point.push(r);
                        }
                        tracing::info_span!("Isolated old cubic bind").in_scope(|| cubic.bind(r));
                    }
                    if axis < 2 {
                        tracing::info_span!("Isolated old cubic axis transition")
                            .in_scope(|| cubic.next());
                    }
                }
            }
            let mut point = high;
            point.extend(rows_point);
            ps.add_scalars(&cubic.value());
            (mu, point)
        };
        let _normalization = tracing::info_span!("Isolated old low normalization").entered();
        let scales: [F128; 3] = std::array::from_fn(|_| ps.sample());
        let row_point = point.split_off(self.instance_bits - 6);
        let aa = eq_table(&row_point);
        let rows: Vec<_> = (0..3)
            .flat_map(|port| {
                let aa = &aa;
                (0..self.rows)
                    .map(move |row| (aa[row] * scales[port], self.abc[port][row].as_slice()))
            })
            .collect();
        let mut norm = tracing::info_span!("Isolated old original slice fold")
            .in_scope(|| rs64::normalize(&rows, &eq_table(&point)));
        let mut weights = mu;
        let mut low = vec![];
        for _ in 0..6 {
            let polynomial = crate::kernels::sumcheck::product_round(&weights, &norm);
            ps.add_round_poly(&polynomial, false);
            let r = ps.sample();
            low.push(r);
            poly::fold(&mut norm, r);
            poly::fold(&mut weights, r);
        }
        ps.add_scalar(norm[0]);
        low.extend(point);
        Ok(Endpoint {
            instances: scalars(&low),
            rows: scalars(&row_point),
            scales: scales.map(scalar),
            value: scalar(norm[0]),
        })
    }

    /// Real transcript verification, retaining an explicit original-ABC claim.
    pub fn read(&self, proof: &[u8], iv: Digest, context: Digest) -> Result<Endpoint> {
        let mut t = Transcript::new(proof, iv, context, true);
        for expected in self.header() {
            if t.next_scalar()? != scalar(expected) {
                return Err(error("old local header mismatch"));
            }
        }
        t.grind_check(grinding_bits((self.instance_bits + self.row_bits) as u128))?;
        let query = t.samples(self.instance_bits + self.row_bits);
        let (qy, qa) = query.split_at(self.instance_bits);
        let message = t.next_scalars(64)?;
        t.grind_check(grinding_bits(public_rs64::PRODUCT_DEGREE))?;
        let zeta = t.sample();
        let mu = public_rs64::weights(zeta);
        let mut value = public_rs64::evaluate(&message, zeta);
        let mut point = vec![];
        for _ in 0..self.instance_bits - 6 + self.row_bits {
            let polynomial = t.sumcheck_round_poly(4, value, None)?;
            let r = t.sample();
            value = poly_eval(&polynomial, r);
            point.push(r);
        }
        let (high, row_point) = point.split_at(self.instance_bits - 6);
        let fixed = high.len().min(public_rs64::INNER);
        let pack = high[..fixed].iter().enumerate().fold(E::ONE, |v, (i, &r)| {
            v * (E::ONE + r * (E::ONE + public_rs64::inner()[1 << i]))
        });
        let weight = pack * eq_eval(&qy[6 + fixed..], &high[fixed..]) * eq_eval(qa, row_point);
        let terminal: [E; 3] = t.next_scalars(3)?.try_into().unwrap();
        if value != weight * (terminal[0] * terminal[1] + terminal[2]) {
            return Err(error("old isolated cubic terminal mismatch"));
        }
        let scales: [E; 3] = t.samples(3).try_into().unwrap();
        value = portable_dot(&scales, &terminal);
        let mut low = vec![];
        for _ in 0..6 {
            let polynomial = t.sumcheck_round_poly(3, value, None)?;
            let r = t.sample();
            value = poly_eval(&polynomial, r);
            low.push(r);
        }
        let merged = t.next_scalar()?;
        let mut folded = mu.to_vec();
        for &r in &low {
            for i in 0..folded.len() / 2 {
                folded[i] = folded[2 * i] + r * (folded[2 * i] + folded[2 * i + 1]);
            }
            folded.truncate(folded.len() / 2);
        }
        if value != folded[0] * merged {
            return Err(error("old isolated low normalization mismatch"));
        }
        t.finish()?;
        low.extend(high);
        Ok(Endpoint {
            instances: low,
            rows: row_point.to_vec(),
            scales,
            value: merged,
        })
    }

    /// Independent byte-lookup contraction of the original packed ABC. This is
    /// outside every measured proof stage; it closes the conditional endpoint
    /// against known arrays without pretending to supply a PCS commitment.
    pub fn evaluate_endpoint(&self, endpoint: &Endpoint) -> Result<E> {
        if endpoint.instances.len() != self.instance_bits || endpoint.rows.len() != self.row_bits {
            return Err(error("old endpoint geometry mismatch"));
        }
        let low = eq_table(
            &endpoint.instances[..6]
                .iter()
                .copied()
                .map(native)
                .collect::<Vec<_>>(),
        );
        let high = eq_table(
            &endpoint.instances[6..]
                .iter()
                .copied()
                .map(native)
                .collect::<Vec<_>>(),
        );
        let row_weights = eq_table(
            &endpoint
                .rows
                .iter()
                .copied()
                .map(native)
                .collect::<Vec<_>>(),
        );
        let mut lookup = [[Z; 256]; 8];
        for byte in 0..8 {
            for mask in 1usize..256 {
                let bit = mask.trailing_zeros() as usize;
                lookup[byte][mask] = lookup[byte][mask & (mask - 1)] + low[8 * byte + bit];
            }
        }
        let jobs = 3 * self.rows;
        let value = parallel::map_reduce(
            jobs,
            || Z,
            |job| {
                let port = job / self.rows;
                let row = job % self.rows;
                let scale = row_weights[row] * native(endpoint.scales[port]);
                let mut sum = Z;
                for (&word, &weight) in self.abc[port][row].iter().zip(&high) {
                    let bits = word
                        .to_le_bytes()
                        .iter()
                        .enumerate()
                        .fold(Z, |sum, (i, &byte)| sum + lookup[i][byte as usize]);
                    sum += bits * weight;
                }
                scale * sum
            },
            |a, b| a + b,
        );
        Ok(scalar(value))
    }
}

/// Known-data endpoint oracle for a word chiplet. No commitment or extra
/// challenge is introduced. The returned value must equal its local target.
pub fn evaluate_word_ports(
    functionals: &[crate::word_chiplets::bit_bridge::WordFunctional],
    ports: &[&[u64]],
) -> Result<E> {
    if functionals.len() != ports.len() {
        return Err(error("word endpoint port count mismatch"));
    }
    let mut total = Z;
    for (functional, words) in functionals.iter().zip(ports) {
        if words.len() > functional.domain_size() {
            return Err(error("word endpoint domain mismatch"));
        }
        let point: Vec<_> = functional.point().iter().copied().map(native).collect();
        let weights = eq_table(&point);
        let subtotal = parallel::map_reduce(
            words.len().div_ceil(4096),
            || Z,
            |block| {
                let first = 4096 * block;
                let end = words.len().min(first + 4096);
                (first..end).fold(Z, |sum, i| {
                        sum + native(functional.apply_input(scalar(weights[i]))).mul_base(F64(words[i]))
                })
            },
            |a, b| a + b,
        );
        total += subtotal;
    }
    Ok(scalar(total))
}
