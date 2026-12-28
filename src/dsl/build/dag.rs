//! One constructor run describes one complete path. A decision never
//! dispatches a component or creates an extra permutation tuple.
use super::*;

/// Control flow for ordinary components and inline helpers.
pub trait Dag {
    /// One-bit WG1 hint. Both alternatives must be valid independently.
    /// A private hint stays private. No assertion is emitted.
    fn decide(&mut self, condition: impl Into<Val>) -> bool;

    /// Choose and constrain the bit to the chosen value on **both** paths.
    fn branch(&mut self, condition: AffineUN) -> bool;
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
        let choices = self.choices.expect("decisions require a linked component");
        // A constructor replay supplies a prefix. Newly encountered edges
        // go left. Preview checks the exact number of answers after the run.
        let taken = choices
            .get(self.data.decisions.len())
            .copied()
            .unwrap_or(false);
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
}

impl BuiltComponent {
    pub fn decisions(&self) -> &[Decision] {
        &self.decisions
    }
}

/// Replay exactly once per leaf. A short-circuit return can make the next
/// path shorter or longer, so only keep answers up to the edge we flip.
pub(in crate::dsl) fn replay(
    symbol: &str,
    mut build: impl FnMut(&[bool]) -> crate::Result<BuiltComponent>,
) -> crate::Result<Vec<BuiltComponent>> {
    let mut paths = Vec::<BuiltComponent>::new();
    let mut prefix = Vec::new();
    loop {
        let c = build(&prefix)?;
        if prefix.len() > c.decisions.len() {
            return Err(crate::Error::Description(format!(
                "{symbol} changed decisions during replay"
            )));
        }
        if let Some(first) = paths.first() {
            if !c
                .ir
                .inputs
                .iter()
                .map(|v| v.bits())
                .eq(first.ir.inputs.iter().map(|v| v.bits()))
                || !c.ir.output_bits().eq(first.ir.output_bits())
                || c.ir.receipt != first.ir.receipt
                || c.metadata != first.metadata
                || c.custom.is_some()
                || first.custom.is_some()
            {
                return Err(crate::Error::Description(format!(
                    "{symbol} has incompatible paths at {prefix:?}"
                )));
            }
        }
        paths.push(c);
        let decisions = paths.last().unwrap().decisions();
        let Some(i) = decisions.iter().rposition(|d| !d.taken) else {
            break;
        };
        prefix.clear();
        prefix.extend(decisions[..i].iter().map(|d| d.taken));
        prefix.push(true);
    }
    Ok(paths)
}

impl BuiltProgram {
    pub(in crate::dsl) fn link_paths(
        root: usize,
        families: Vec<(&'static str, Vec<BuiltComponent>)>,
        dispatch: Vec<Vec<(usize, usize)>>,
    ) -> Self {
        let mut entries = Vec::with_capacity(families.len());
        let mut extra = Vec::new();
        let mut paths = Vec::with_capacity(families.len());
        for (i, (symbol, family)) in families.into_iter().enumerate() {
            let mut family = family.into_iter();
            entries.push((symbol, family.next().unwrap()));
            let start = dispatch.len() + extra.len();
            paths.push(
                std::iter::once(i)
                    .chain(start..start + family.len())
                    .collect(),
            );
            extra.extend(family.map(|c| (symbol, c)));
        }
        entries.extend(extra);
        let (symbols, components) = entries.into_iter().unzip();
        Self {
            root,
            dispatch,
            symbols,
            components,
            paths,
        }
    }
}
