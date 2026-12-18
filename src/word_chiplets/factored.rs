//! Pull image claims back into sparse point/additive-map terms on primary words.
//!
//! A tile preserves its low visit coordinates. Its fixed image selector is
//! absorbed inside the additive map; its fixed source address is appended to
//! the point. Thus no dense secondary or primary coefficient table is needed.
//! In particular, a ring map is applied to Boolean equality weights here, not
//! commuted with interpolation at a non-Boolean terminal point.
use super::{
    bit_bridge::WordFunctional, dyadic::WordLayout, functional::Rank1Term,
    matrix::multiply_extension_word, tiling::ChipletId, weight_table::multiply,
};
use crate::{E, Error, ErrorPath, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum ImageTerm {
    Point(Rank1Term),
    Additive {
        chiplet: ChipletId,
        port: u16,
        scale: E,
        functional: WordFunctional,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaledPoint {
    /// Full stack point; fixed high source-address bits are explicit.
    pub point: Vec<E>,
    pub scale: E,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdditivePoint {
    /// Full stack point; its high source-address coordinates are Boolean.
    pub point: Vec<E>,
    /// Psi(v) = sum_i coefficients[i] * v^(2^i).
    /// These describe the map, rather than the MLE of its table.
    pub coefficients: [E; 64],
    /// Psi on the 128 GF(2) coordinate basis vectors of E. The existing PCS
    /// ring kernels project lanes using these without 64 distinct point dots.
    #[cfg(feature = "prover")]
    pub coordinate_images: [E; 128],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoredPullback {
    pub stack_log: usize,
    pub points: Vec<ScaledPoint>,
    pub additive: Vec<AdditivePoint>,
    pub constant: E,
}

impl FactoredPullback {
    pub fn validate(&self) -> Result<()> {
        if self.stack_log >= usize::BITS as usize
            || self
                .points
                .iter()
                .any(|term| term.point.len() != self.stack_log)
            || self
                .additive
                .iter()
                .any(|term| term.point.len() != self.stack_log)
        {
            return Err(invalid("malformed factored opening term dimensions"));
        }
        Ok(())
    }

    /// Transparent coefficient MLE used by WHIR's terminal check. The
    /// Frobenius powers belong on the original point, not the query point.
    pub fn evaluate(&self, point: &[E]) -> Result<E> {
        self.validate()?;
        if point.len() != self.stack_log {
            return Err(invalid("factored opening point width mismatch"));
        }
        let mut groups: BTreeMap<PointKey, PrefixWeights> = BTreeMap::new();
        for term in &self.points {
            collect_prefix_weight(&mut groups, &term.point, point, &[term.scale]);
        }
        for term in &self.additive {
            collect_prefix_weight(&mut groups, &term.point, point, &term.coefficients);
        }
        let mut out = E::ZERO;
        for group in groups.into_values() {
            let mut frobenius = group.prefix;
            let active_coefficients = group
                .coefficients
                .iter()
                .rposition(|&coefficient| coefficient != E::ZERO)
                .map_or(0, |last| last + 1);
            for &coefficient in &group.coefficients[..active_coefficients] {
                if coefficient != E::ZERO {
                    out += multiply(coefficient, eq_eval(&frobenius, &point[..frobenius.len()]));
                }
                for coordinate in &mut frobenius {
                    *coordinate = multiply(*coordinate, *coordinate);
                }
            }
        }
        Ok(out)
    }
}

type PointKey = Vec<(u64, u64)>;
fn key(point: &[E]) -> PointKey {
    point.iter().map(|r| (r.c0, r.c1)).collect()
}

/// Fixed source-address bits are unchanged by every Frobenius power. At a
/// particular verifier query their equality factor is therefore a scalar
/// common to all 64 coefficients. Only the remaining prefix needs squaring.
struct PrefixWeights {
    prefix: Vec<E>,
    coefficients: [E; 64],
}

fn collect_prefix_weight(
    groups: &mut BTreeMap<PointKey, PrefixWeights>,
    source_point: &[E],
    query_point: &[E],
    coefficients: &[E],
) {
    let prefix_len = source_point
        .iter()
        .rposition(|&coordinate| coordinate != E::ZERO && coordinate != E::ONE)
        .map_or(0, |last| last + 1);
    let suffix_weight = eq_eval(&source_point[prefix_len..], &query_point[prefix_len..]);
    if suffix_weight == E::ZERO {
        return;
    }
    let group = groups
        .entry(key(&source_point[..prefix_len]))
        .or_insert_with(|| PrefixWeights {
            prefix: source_point[..prefix_len].to_vec(),
            coefficients: [E::ZERO; 64],
        });
    for (sum, &coefficient) in group.coefficients.iter_mut().zip(coefficients) {
        *sum += multiply(suffix_weight, coefficient);
    }
}

impl WordLayout<'_> {
    /// Compile a functional on the images into a sparse functional on the
    /// committed stack. `stack_log` includes the PCS minimum domain, so every
    /// short live tile retains all of its higher zero selectors.
    pub fn factored_pullback(
        &self,
        terms: &[ImageTerm],
        stack_log: usize,
    ) -> Result<FactoredPullback> {
        self.factored_pullback_inner(terms, stack_log, true)
    }

    /// Build only the coefficient functional. Neither verification nor the
    /// prover's public basis selection needs 128-coordinate projection images.
    /// The identity basis also uses this descriptor without those images.
    pub fn factored_pullback_coefficients(
        &self,
        terms: &[ImageTerm],
        stack_log: usize,
    ) -> Result<FactoredPullback> {
        self.factored_pullback_inner(terms, stack_log, false)
    }

    fn factored_pullback_inner(
        &self,
        terms: &[ImageTerm],
        stack_log: usize,
        coordinate_images: bool,
    ) -> Result<FactoredPullback> {
        let _ = coordinate_images;
        if stack_log >= usize::BITS as usize || (1usize << stack_log) < self.primary.word_count() {
            return Err(invalid("factored opening stack is too short"));
        }
        let mut points: BTreeMap<PointKey, ScaledPoint> = BTreeMap::new();
        let mut additive: BTreeMap<PointKey, AdditivePoint> = BTreeMap::new();
        let mut constant = E::ZERO;
        for term in terms {
            let (chiplet, port, scale, point, functional) = match term {
                ImageTerm::Point(t) => (t.chiplet, t.port, t.scale, t.point.as_slice(), None),
                ImageTerm::Additive {
                    chiplet,
                    port,
                    scale,
                    functional,
                } => (
                    *chiplet,
                    *port,
                    *scale,
                    functional.point(),
                    Some(functional),
                ),
            };
            let shape = &self.shapes[self.shape_index(chiplet)?];
            if usize::from(port) >= usize::from(shape.signature.ports)
                || point.len() >= usize::BITS as usize
                || point.len() < shape.padded_instances.ilog2() as usize
            {
                return Err(invalid("factored image point or port dimensions disagree"));
            }
            if scale == E::ZERO {
                continue;
            }
            for tile in &shape.tiles {
                let free = usize::from(tile.visit_log);
                if free > stack_log {
                    return Err(invalid("factored source tile exceeds stack"));
                }
                let high = eq_index(&point[free..], tile.dense_offset >> free);
                let component = &self.components[tile.component as usize];
                let invocation = &component.invocations[tile.invocation as usize];
                let expression =
                    &component.matrix.rows[invocation.image_rows[usize::from(port)] as usize];
                let mass = functional.map_or(high, |f| f.apply_input(high));
                constant += multiply_extension_word(multiply(scale, mass), expression.constant);
                for entry in &expression.terms {
                    let source = self.primary.source_base(
                        tile.component,
                        entry.column,
                        tile.visit_start,
                        tile.visit_log,
                    )?;
                    let source_point: Vec<_> = (0..stack_log)
                        .map(|bit| {
                            if bit < free {
                                point[bit]
                            } else if source >> bit & 1 == 1 {
                                E::ONE
                            } else {
                                E::ZERO
                            }
                        })
                        .collect();
                    let output_scale = multiply_extension_word(scale, entry.coefficient);
                    if let Some(functional) = functional {
                        let term =
                            additive
                                .entry(key(&source_point))
                                .or_insert_with(|| AdditivePoint {
                                    point: source_point,
                                    coefficients: [E::ZERO; 64],
                                    #[cfg(feature = "prover")]
                                    coordinate_images: [E::ZERO; 128],
                                });
                        let mut high_power = high;
                        for (coefficient, &input) in
                            term.coefficients.iter_mut().zip(functional.coefficients())
                        {
                            *coefficient += multiply(output_scale, multiply(input, high_power));
                            high_power = multiply(high_power, high_power);
                        }
                        #[cfg(feature = "prover")]
                        if coordinate_images {
                            for (index, image) in term.coordinate_images.iter_mut().enumerate() {
                                let basis = if index < 64 {
                                    E::new(1u64 << index, 0)
                                } else {
                                    E::new(0, 1u64 << (index - 64))
                                };
                                *image += multiply(
                                    output_scale,
                                    functional.apply_input(multiply(high, basis)),
                                );
                            }
                        }
                    } else {
                        let term =
                            points
                                .entry(key(&source_point))
                                .or_insert_with(|| ScaledPoint {
                                    point: source_point,
                                    scale: E::ZERO,
                                });
                        term.scale += multiply(output_scale, high);
                    }
                }
            }
        }
        Ok(FactoredPullback {
            stack_log,
            points: points
                .into_values()
                .filter(|term| term.scale != E::ZERO)
                .collect(),
            additive: additive
                .into_values()
                .filter(|term| term.coefficients.iter().any(|&c| c != E::ZERO))
                .collect(),
            constant,
        })
    }
}

fn eq_index(point: &[E], address: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |v, (bit, &r)| {
        multiply(
            v,
            if address >> bit & 1 == 1 {
                r
            } else {
                E::ONE + r
            },
        )
    })
}
fn eq_eval(left: &[E], right: &[E]) -> E {
    left.iter()
        .zip(right)
        .fold(E::ONE, |v, (&r, &x)| multiply(v, E::ONE + r + x))
}
fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
