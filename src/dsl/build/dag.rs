//! One constructor run describes one complete path. A decision never
//! dispatches a component or creates an extra permutation tuple.
use super::*;

/// Requested correspondence with a shared physical relation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Matching {
    /// Keep both sides in logical allocation order. Prefer this.
    #[default]
    Ordered,
    /// Infer a permutation of whole witnesses with targets fixed.
    Witnesses,
    /// Infer a permutation of whole target rows with witnesses fixed.
    Targets,
}

/// A request to check and share a relation. This is independent of dispatch IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Conformation {
    pub name: &'static str,
    pub matching: Matching,
}

/// Declare once and import the same constant in all participating bodies.
/// Use `conformation!(pub NORMAL);` or `conformation!(pub NORMAL, Witnesses);`.
#[macro_export]
macro_rules! conformation {
    ($vis:vis $name:ident) => { $crate::conformation!($vis $name, Ordered); };
    ($vis:vis $name:ident, $how:ident) => {
        $vis const $name: $crate::dsl::build::Conformation = $crate::dsl::build::Conformation {
            name: concat!(module_path!(), "::", stringify!($name)),
            matching: $crate::dsl::build::Matching::$how,
        };
    };
}

/// Control flow for ordinary components and inline helpers.
pub trait Dag {
    /// One-bit WG1 hint. Both alternatives must be valid independently.
    /// A private hint stays private. No assertion is emitted.
    fn decide(&mut self, condition: impl Into<Val>) -> bool;

    /// Choose and constrain the bit to the chosen value on **both** paths.
    fn branch(&mut self, condition: AffineUN) -> bool;

    /// Request sharing of this entire path, including everything before
    /// the decision. Omitting this gives the path its own relation.
    fn share_as(&mut self, relation: Conformation);
}

/// `after_advice` counts sites already issued, including zero-result effects.
/// Later effects depend on taking this edge even without a data dependency.
#[derive(Clone, Copy, Debug)]
pub struct Decision {
    pub condition: Val,
    pub taken: bool,
    pub after_advice: usize,
}

impl<C: Config> Dag for Builder<'_, C> {
    #[track_caller]
    fn decide(&mut self, condition: impl Into<Val>) -> bool {
        let condition = condition.into();
        self.validate(condition.expression);
        assert_eq!(condition.bits(), 1, "DAG decisions require one bit");
        let choices = self
            .choices
            .expect("DAG lowering is unavailable, use target.preview()");
        let taken = *choices
            .get(self.data.decisions.len())
            .expect("missing preview decision");
        self.data.decisions.push(Decision {
            condition,
            taken,
            after_advice: self.data.ir.advice.len(),
        });
        taken
    }

    #[track_caller]
    fn branch(&mut self, condition: AffineUN) -> bool {
        let taken = self.decide(condition);
        let bit = self.constant(1, &[u64::from(taken)]);
        self.assert_and(condition, condition, bit);
        taken
    }

    #[track_caller]
    fn share_as(&mut self, relation: Conformation) {
        self.choices
            .expect("conformation matching is unavailable, use target.preview()");
        assert!(
            self.data.conformation.is_none(),
            "duplicate conformation on one path"
        );
        self.data.conformation = Some(relation);
    }
}

impl BuiltComponent {
    pub fn decisions(&self) -> &[Decision] {
        &self.decisions
    }

    /// A preview records the requested match. It does not establish equivalence.
    pub fn conformation(&self) -> Option<Conformation> {
        self.conformation
    }
}
