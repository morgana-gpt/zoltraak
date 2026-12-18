//! Closed-form contraction of rank-one chiplet word claims through both tilings.
//!
//! A term is scale · eq(point, chiplet_address) on one chiplet port. Ring-switched
//! claims have 64 such Frobenius terms; ordinary word claims need one per port.
//! The verifier walks public matrix nonzeros and dyadic blocks, never visits.
use super::{
    dyadic::WordLayout,
    matrix::multiply_extension_word,
    tiling::{ChipletId, DenseWeights},
};
use crate::{E, Error, ErrorPath, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rank1Term {
    pub chiplet: ChipletId,
    pub port: u16,
    pub scale: E,
    pub point: Vec<E>,
}

impl Rank1Term {
    pub fn weights_prefix(&self, prefix: usize) -> Result<Vec<E>> {
        if self.point.len() >= usize::BITS as usize || prefix > 1usize << self.point.len() {
            return Err(invalid("rank-one prefix outside its cube"));
        }
        Ok(super::weight_table::scaled_eq_prefix(
            &self.point,
            prefix,
            self.scale,
        ))
    }

    pub fn weights_range(&self, start: usize, length: usize) -> Result<Vec<E>> {
        super::weight_table::scaled_eq_range(&self.point, start, length, self.scale)
            .ok_or_else(|| invalid("rank-one range outside its cube or allocation limit"))
    }
    pub fn weights_range_into(&self, start: usize, output: &mut [E]) -> Result<()> {
        super::weight_table::scaled_eq_range_into(&self.point, start, output, self.scale)
            .ok_or_else(|| invalid("rank-one range outside its cube"))
    }
    pub fn sum_range(&self, start: usize, length: usize) -> Result<E> {
        super::weight_table::scaled_eq_range_sum(&self.point, start, length, self.scale)
            .ok_or_else(|| invalid("rank-one range outside its cube"))
    }
}

impl WordLayout<'_> {
    fn validate_term(&self, term: &Rank1Term) -> Result<usize> {
        let index = self.shape_index(term.chiplet)?;
        let shape = &self.shapes[index];
        if usize::from(term.port) >= usize::from(shape.signature.ports)
            || term.point.len() >= usize::BITS as usize
            || term.point.len() < shape.padded_instances.ilog2() as usize
        {
            return Err(invalid(
                "rank-one chiplet port or point dimensions disagree",
            ));
        }
        Ok(index)
    }

    /// Convenience for the prover; a local bridge may supply its weights more
    /// efficiently directly. The verifier uses evaluate_pullback instead.
    pub fn materialize_functional(&self, terms: &[Rank1Term]) -> Result<Vec<DenseWeights>> {
        for term in terms {
            self.validate_term(term)?;
        }
        let mut out: Vec<_> = self
            .shapes
            .iter()
            .map(|shape| DenseWeights {
                id: shape.signature.id,
                ports: vec![
                    vec![E::ZERO; shape.padded_instances];
                    usize::from(shape.signature.ports)
                ],
            })
            .collect();
        for term in terms {
            let index = self.shape_index(term.chiplet)?;
            let weights = term.weights_prefix(self.shapes[index].padded_instances)?;
            for (out, weight) in out[index].ports[usize::from(term.port)]
                .iter_mut()
                .zip(weights)
            {
                *out += weight;
            }
        }
        Ok(out)
    }

    /// Contract only the known affine offsets of the public image map.
    ///
    /// On a tile with `free` visit coordinates, summing the rank-one weights
    /// over those coordinates gives one. Its contribution is therefore the
    /// image-row constant times `scale * eq(point[free..], dense_offset >> free)`.
    /// Extra point coordinates remain fixed to zero, as in evaluate_pullback.
    /// No compact primary point, source address, or matrix nonzero is needed.
    pub fn affine_constant(&self, terms: &[Rank1Term]) -> Result<E> {
        let mut constant = E::ZERO;
        for term in terms {
            let shape = &self.shapes[self.validate_term(term)?];
            if term.scale == E::ZERO {
                continue;
            }
            for tile in &shape.tiles {
                let component = &self.components[tile.component as usize];
                let invocation = &component.invocations[tile.invocation as usize];
                let expression =
                    &component.matrix.rows[invocation.image_rows[usize::from(term.port)] as usize];
                if expression.constant == 0 {
                    continue;
                }
                let free = usize::from(tile.visit_log);
                let image_weight =
                    term.scale * eq_index(&term.point[free..], tile.dense_offset >> free);
                constant += multiply_extension_word(image_weight, expression.constant);
            }
        }
        Ok(constant)
    }

    /// Return (MLE of the compact primary coefficients at compact_point,
    /// affine constant). Work is independent of visit count except its dyadic
    /// partition's ≤32 blocks and address bit widths.
    pub fn evaluate_pullback(&self, terms: &[Rank1Term], compact_point: &[E]) -> Result<(E, E)> {
        if compact_point.len() >= usize::BITS as usize
            || (1usize << compact_point.len()) < self.primary.word_count()
        {
            return Err(invalid("compact primary point is too short"));
        }
        let mut value = E::ZERO;
        let mut constant = E::ZERO;
        for term in terms {
            let shape = &self.shapes[self.validate_term(term)?];
            let matched: Vec<_> = std::iter::once(E::ONE)
                .chain(
                    term.point
                        .iter()
                        .zip(compact_point)
                        .scan(E::ONE, |acc, (&r, &t)| {
                            *acc *= E::ONE + r + t;
                            Some(*acc)
                        }),
                )
                .collect();
            for tile in &shape.tiles {
                let free = usize::from(tile.visit_log);
                let image_weight =
                    term.scale * eq_index(&term.point[free..], tile.dense_offset >> free);
                let component = &self.components[tile.component as usize];
                let invocation = &component.invocations[tile.invocation as usize];
                let expression =
                    &component.matrix.rows[invocation.image_rows[usize::from(term.port)] as usize];
                constant += multiply_extension_word(image_weight, expression.constant);
                if free > compact_point.len() && !expression.terms.is_empty() {
                    return Err(invalid("primary point is shorter than a live source tile"));
                }
                for entry in &expression.terms {
                    let source = self.primary.source_base(
                        tile.component,
                        entry.column,
                        tile.visit_start,
                        tile.visit_log,
                    )?;
                    let source_weight = eq_index(&compact_point[free..], source >> free);
                    value += multiply_extension_word(
                        image_weight * source_weight * matched[free],
                        entry.coefficient,
                    );
                }
            }
        }
        Ok((value, constant))
    }
}

fn eq_index(point: &[E], address: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |out, (bit, &r)| {
        out * if address >> bit & 1 == 1 {
            r
        } else {
            E::ONE + r
        }
    })
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
