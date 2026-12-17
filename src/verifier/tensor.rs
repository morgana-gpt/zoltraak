//! One program-bound functional of T and the §14 reduction to a single point.
use super::{Predicate, Verification};
use super::{
    Verifier,
    protocol::Scalar,
    shape::{CHANNELS, Program},
};
use crate::{
    Digest, E,
    transcript::{ONE, eq_eval, eq_index},
};

/// Local operand weights. Tuple coordinates occupy the low word bits of a,
/// followed by the slot. A virtual final product-tree selector may exceed
/// the actual slot width and contributes its zero-padding factor here.
#[derive(Clone, Debug)]
pub(super) struct Operands<F = E> {
    pub native: Vec<F>,
    pub boolean: Vec<F>,
    pub slot: Vec<F>,
    pub gamma: Vec<F>,
    pub scales: [F; 8],
}
impl Operands {
    fn at(&self, p: &Program, op: &[E], a: &[E]) -> E {
        let w = p.words();
        let s = p.slots();
        let gamma = self
            .gamma
            .iter()
            .enumerate()
            .map(|(j, &v)| v * eq_index(&a[..w], j))
            .sum::<E>();
        let tuple = gamma
            * eq_eval(&self.slot[..s], &a[w..w + s])
            * eq_index(&self.slot[s..], 0)
            * eq_index(&a[w + s..], 0);
        let native = eq_eval(a, &self.native);
        let boolean = eq_eval(a, &self.boolean);
        CHANNELS
            .iter()
            .enumerate()
            .map(|(i, _)| {
                self.scales[i]
                    * eq_index(op, i)
                    * match i {
                        0..=2 => native,
                        3..=5 => boolean,
                        _ => tuple,
                    }
            })
            .sum::<E>()
    }
}
/// A fresh conditional obligation from a fully read tiled proof.
#[derive(Clone, Debug)]
pub struct TemplateClaim<F = E> {
    pub(super) identity: Digest,
    pub(super) operands: Operands<F>,
    pub(super) u: Vec<F>,
    pub(super) z0: Vec<F>,
    pub(super) z: Vec<F>,
    pub value: F,
}
fn triple(a: &[E], b: &[E], c: &[E]) -> E {
    a.iter().zip(b).zip(c).fold(ONE, |v, ((&x, &y), &z)| {
        v * ((ONE + x) * (ONE + y) * (ONE + z) + x * y * z)
    })
}
impl TemplateClaim {
    pub fn program_id(&self) -> Digest {
        self.identity
    }
    pub(super) fn weight(&self, p: &Program, t: &[E]) -> E {
        let (op, t) = t.split_at(3);
        let (a, t) = t.split_at(usize::from(p.output_bits));
        let (u, z) = t.split_at(1 + usize::from(p.input_bits));
        self.operands.at(p, op, a) * eq_eval(&self.u, u) * triple(&self.z0, &self.z, z)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accumulator {
    pub program_id: Digest,
    pub point: Vec<E>,
    pub value: E,
}
impl Verifier {
    /// Discharge a fresh weighted claim against the authoritative graph.
    #[cfg_attr(
        feature = "profile-verifier",
        tracing::instrument(name = "Decide program tensor", skip_all)
    )]
    pub fn decide_fresh(&self, q: &TemplateClaim) -> Predicate {
        q.identity == self.id
            && self
                .program
                .matrices
                .fresh(&self.program, q)
                .is_ok_and(|actual| actual == q.value)
    }
    pub(super) fn check_fresh<F: Scalar>(
        &self,
        q: &TemplateClaim<F>,
        check_equal: impl FnOnce(F, F, &'static str) -> Verification<()>,
    ) -> Verification<()> {
        crate::error::require_predicate(q.identity == self.id)?;
        let actual = self
            .program
            .matrices
            .fresh_scalar(&self.program, q)
            .map_err(|_| ())
            .map_or_else(
                |_| std::ops::ControlFlow::Break(()),
                std::ops::ControlFlow::Continue,
            )?;
        check_equal(actual, q.value, "tiled coefficient functional")
    }
    pub fn decide_accumulator(&self, q: &Accumulator) -> Predicate {
        q.program_id == self.id
            && q.point.len() == self.program.tensor_dimension()
            && self
                .program
                .matrices
                .evaluate(&self.program, &q.point)
                .is_ok_and(|actual| actual == q.value)
    }
}
