//! The fixed tensor on (channel, word within row, remaining row bits, source, component).
//! Splitting the row at the tuple word boundary also gives access to each port matrix
//! independently, as required by the fresh claim's independent word challenges.
use super::{
    shape::{Channel, Component, Entry, Program, ProgramShape, View},
    tensor::TemplateClaim,
};
use crate::{
    E, Error, Result,
    description::SubcircuitBlock,
    recursive_tensor::{Contents, Description, NodeId, Patch},
    transcript::eq_index,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    sync::OnceLock,
};

/// Experimental prover-only Boolean matrix evaluation. The default retains
/// selected-root traversal; level modes evaluate the complete Boolean group.
/// ParallelLevels must not be used from a nested parallel pool task.
#[cfg(feature = "prover")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExperimentalBooleanMatrixEvaluation {
    #[default]
    SelectedRoots,
    SerialLevels,
    ParallelLevels,
}

/// Read-only capacities of the private experimental structural cache; no field values.
#[cfg(feature = "prover")]
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ExperimentalBooleanMatrixPlanStatistics {
    pub roots: usize,
    pub closure_nodes: usize,
    pub levels: usize,
    pub widest_level: usize,
    pub factor_descriptors: usize,
    pub factor_occurrences: usize,
    pub capacity_bytes: usize,
}

/// Authoritative matrix key. The serialized form consists of one tensor graph
/// and its root. The fresh-claim directory is derived from the root's patches.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matrices {
    dag: Description,
    root: NodeId,
    // All roots in one group use the same point for a fresh claim.
    #[serde(skip)]
    groups: OnceLock<[Vec<LocalMatrix>; 3]>,
    #[cfg(feature = "prover")]
    #[serde(skip)]
    boolean_level_plan: OnceLock<crate::recursive_tensor::NativeLevelPlan>,
    #[cfg(feature = "prover")]
    #[serde(skip)]
    boolean_evaluation: ExperimentalBooleanMatrixEvaluation,
}

#[derive(Clone, Copy, Debug)]
struct LocalMatrix {
    root: NodeId,
    component: usize,
    channel: usize,
    word: usize,
}

impl Matrices {
    pub fn compile(
        program: &ProgramShape,
        entries: &[Entry],
        hints: &[(u32, SubcircuitBlock)],
    ) -> Result<Self> {
        if let std::ops::ControlFlow::Break(detail) = program.validate() {
            return Err(matrix_error(detail));
        }
        if let std::ops::ControlFlow::Break(detail) = program.validate_entries(entries) {
            return Err(matrix_error(detail));
        }
        let word_bits = program.words();
        let high_bits = usize::from(program.output_bits) - word_bits;
        let source_bits = 1 + usize::from(program.input_bits);
        let mask = (1usize << word_bits) - 1;
        let mut by_matrix = BTreeMap::new();
        for entry in entries {
            let row = entry.row as usize;
            let port = matches!(entry.channel, Channel::Left | Channel::Right);
            let word = if port { row & mask } else { 0 };
            let matrix = (entry.channel as usize, entry.component as usize, word);
            let source = entry.column.map_or(1, |x| 2 * x as usize);
            by_matrix
                .entry(matrix)
                .or_insert_with(Vec::new)
                .push((row, source, entry.value()));
        }

        let mut dag = Description::new(5);
        let mut patches = Vec::with_capacity(by_matrix.len());
        let slot_bits = program.slots();
        for ((channel, component, word), entries) in by_matrix {
            let group = match channel {
                0..=2 => 0,
                3..=5 => 1,
                _ => 2,
            };
            let (lo, hi) = if group == 2 {
                (0, slot_bits)
            } else {
                (word_bits, high_bits)
            };
            let shape = [0, lo, hi, source_bits, 0];
            let root = if group == 2 {
                dag.append_sparse(
                    shape.to_vec(),
                    entries
                        .into_iter()
                        .map(|(r, x, v)| (vec![0, 0, r >> word_bits, x, 0], v)),
                )?
            } else {
                let hints = hints
                    .iter()
                    .filter(|(id, _)| *id as usize == component)
                    .filter_map(|(_, block)| {
                        let rows = if group == 0 {
                            block.field_rows
                        } else {
                            block.bit_rows
                        };
                        rows.map(|rows| (block, rows))
                    });
                gate_matrix(
                    &mut dag,
                    shape,
                    &program.components[component],
                    hints,
                    entries,
                )?
            };
            patches.push(Patch::new(root, vec![channel, word, 0, 0, component]));
        }
        if let Some(component) = program.components.iter().position(|c| c.keccak) {
            for ((channel, word), root) in fixed_keccak(&mut dag, program, component)? {
                patches.push(Patch::new(root, vec![channel, word, 0, 0, component]));
            }
        }
        let root = dag.tensor(
            vec![3, word_bits, high_bits, source_bits, program.z()],
            patches,
        )?;
        Self::from_description(program, dag, root)
    }

    /// Load an authored graph after checking the matrix-specific coordinate rules.
    pub fn from_description(
        program: &ProgramShape,
        dag: Description,
        root: NodeId,
    ) -> Result<Self> {
        let matrices = Self {
            dag,
            root,
            groups: OnceLock::new(),
            #[cfg(feature = "prover")]
            boolean_level_plan: OnceLock::new(),
            #[cfg(feature = "prover")]
            boolean_evaluation: Default::default(),
        };
        matrices.validate(program)?;
        Ok(matrices)
    }

    fn prepared_groups(&self) -> Result<&[Vec<LocalMatrix>; 3]> {
        self.groups
            .get()
            .ok_or(Error::must_not_happen(crate::ErrorPath::Statement, "matrix graph requires validation"))
    }

    #[cfg(feature = "prover")]
    pub(super) fn set_experimental_boolean_evaluation(&mut self, mode: ExperimentalBooleanMatrixEvaluation) -> Result<()> {
        let groups = self.prepared_groups()?;
        if mode != ExperimentalBooleanMatrixEvaluation::SelectedRoots && self.boolean_level_plan.get().is_none() {
            let _setup = tracing::info_span!("Boolean matrix level plan construction").entered();
            let roots: Vec<_> = groups[1].iter().map(|matrix| matrix.root).collect();
            let plan = self.dag.native_level_plan(&roots)?;
            self.boolean_level_plan.set(plan).unwrap_or_else(|_| unreachable!("exclusive level-plan initialization"));
        }
        self.boolean_evaluation = mode;
        Ok(())
    }

    #[cfg(feature = "prover")]
    pub(super) fn experimental_boolean_plan_statistics(&self) -> Option<ExperimentalBooleanMatrixPlanStatistics> {
        let [roots, closure_nodes, levels, widest_level, factor_descriptors, factor_occurrences, capacity_bytes]
            = self.boolean_level_plan.get()?.statistics();
        Some(ExperimentalBooleanMatrixPlanStatistics { roots, closure_nodes, levels, widest_level,
            factor_descriptors, factor_occurrences, capacity_bytes })
    }

    /// Validate the supplied metadata on every call. Ordinary support and Boolean
    /// coefficient checks operate on the DAG, without sparse expansion. Active
    /// contributions to Boolean channels must themselves have Boolean coefficients.
    /// Keccak uses the canonical fixed-port subgraphs produced by the compiler.
    pub fn validate(&self, program: &ProgramShape) -> Result<()> {
        if let std::ops::ControlFlow::Break(detail) = program.validate() {
            return Err(matrix_error(detail));
        }
        self.dag.validate()?;
        let word_bits = program.words();
        let high_bits = usize::from(program.output_bits) - word_bits;
        let source_bits = 1 + usize::from(program.input_bits);
        let expected_shape = [3, word_bits, high_bits, source_bits, program.z()];
        if self.dag.axis_bits(self.root)? != expected_shape {
            return Err(matrix_error("root dimensions"));
        }
        let Contents::Sum(patches) = &self.dag.definition(self.root)?.contents else {
            return Err(matrix_error("root must be a sum of local matrices"));
        };
        let summaries = support_summaries(&self.dag, self.root)?;
        let mut groups: [Vec<LocalMatrix>; 3] = Default::default();
        let mut seen = HashSet::new();
        let mut keccak_roots = BTreeMap::new();
        let mut mul256_roots = BTreeMap::new();
        for patch in patches {
            let [channel, word, high, source, component] = patch.offsets.as_slice() else {
                return Err(matrix_error("top-level patch rank"));
            };
            let (channel, word, component) = (*channel, *word, *component);
            if channel >= 8
                || component >= program.components.len()
                || *high != 0
                || *source != 0
                || patch.coefficient != [1, 0]
                || !seen.insert((channel, component, word))
            {
                return Err(matrix_error("top-level matrix placement"));
            }
            let group = match channel {
                0..=2 => 0,
                3..=5 => 1,
                _ => 2,
            };
            let (low, high) = if group == 2 {
                (0, program.slots())
            } else {
                (word_bits, high_bits)
            };
            if self.dag.axis_bits(patch.tensor)? != [0, low, high, source_bits, 0]
                || (group != 2 && word != 0)
                || word >= program.tuple_words as usize
            {
                return Err(matrix_error("local matrix dimensions"));
            }
            let support = &summaries[patch.tensor.index()];
            if support.odd_source.is_some_and(|index| index != 1) {
                return Err(matrix_error("interleaved affine source"));
            }
            let info = &program.components[component];
            if group == 1
                && (info.view != View::Bit
                    || !support.boolean_coefficients
                    || support.even_source.is_some_and(|index| {
                        index as u64 / 2 >= info.bit_end(program.input_bits as usize)
                    }))
            {
                return Err(matrix_error("Boolean matrix interpretation"));
            }
            if group == 2
                && !support.empty
                && support.maximum[2] >= info.slots[channel - 6] as usize
            {
                return Err(matrix_error("port slot range"));
            }
            if info.keccak {
                keccak_roots.insert((channel, word), patch.tensor);
            }
            if info.mul256 {
                mul256_roots.insert((channel, word), patch.tensor);
            }
            groups[group].push(LocalMatrix {
                root: patch.tensor,
                component,
                channel,
                word,
            });
        }
        if let Some(component) = program.components.iter().position(|c| c.keccak) {
            let mut expected = Description::new(5);
            let canonical = fixed_keccak(&mut expected, program, component)?;
            if canonical.len() != keccak_roots.len() {
                return Err(matrix_error("fixed Keccak matrix directory"));
            }
            let mut pairs = Vec::with_capacity(canonical.len());
            for (key, canonical) in canonical {
                let Some(&actual) = keccak_roots.get(&key) else {
                    return Err(matrix_error("fixed Keccak matrix directory"));
                };
                pairs.push((actual, canonical));
            }
            if !same_definitions(&self.dag, &expected, pairs)? {
                return Err(matrix_error("fixed Keccak matrix"));
            }
        }
        if let Some(component) = program.components.iter().position(|c| c.mul256) {
            let mut expected = Description::new(5);
            let canonical = fixed_mul256(&mut expected, program, component)?;
            if canonical.len() != mul256_roots.len() {
                return Err(matrix_error("fixed Mul256 matrix directory"));
            }
            let mut pairs = Vec::with_capacity(canonical.len());
            for (key, canonical) in canonical {
                let Some(&actual) = mul256_roots.get(&key) else {
                    return Err(matrix_error("fixed Mul256 matrix directory"));
                };
                pairs.push((actual, canonical));
            }
            if !same_definitions(&self.dag, &expected, pairs)? {
                return Err(matrix_error("fixed Mul256 matrix"));
            }
        }
        let _ = self.groups.set(groups);
        Ok(())
    }

    pub fn description(&self) -> (&Description, NodeId) {
        (&self.dag, self.root)
    }

    pub fn evaluate(&self, program: &ProgramShape, point: &[E]) -> Result<E> {
        if point.len() != program.tensor_dimension() {
            return Err(Error::must_not_happen(crate::ErrorPath::Statement, "matrix evaluation point dimensions"));
        }
        self.prepared_groups()?;
        let (channel, point) = point.split_at(3);
        let (row, point) = point.split_at(usize::from(program.output_bits));
        let (source, component) = point.split_at(1 + usize::from(program.input_bits));
        let (word, high) = row.split_at(program.words());
        self.dag
            .evaluate(self.root, &[channel, word, high, source, component])
    }

    pub(super) fn fresh(&self, program: &ProgramShape, q: &TemplateClaim) -> Result<E> {
        let groups = self.prepared_groups()?;
        let (native_low, native_high) = q.operands.native.split_at(program.words());
        let (bit_low, bit_high) = q.operands.boolean.split_at(program.words());
        let (slots, slot_tail) = q.operands.slot.split_at(program.slots());
        let slot_scale = eq_index(slot_tail, 0);
        let components: Vec<_> = (0..program.components.len())
            .map(|c| eq_index(&q.z0, c) * eq_index(&q.z, c))
            .collect();

        let mut sum = E::ZERO;
        for (group, (word, high)) in [
            (native_low, native_high),
            (bit_low, bit_high),
            (&[][..], slots),
        ]
        .into_iter()
        .enumerate()
        {
            let matrices = &groups[group];
            let roots: Vec<_> = matrices.iter().map(|m| m.root).collect();
            let values = self
                .dag
                .evaluate_roots(&roots, &[&[], word, high, &q.u, &[]])?;
            for (m, value) in matrices.iter().zip(values) {
                let weight = components[m.component] * q.operands.scales[m.channel];
                let term = value * weight;
                sum += if group == 2 {
                    term * q.operands.gamma[m.word] * slot_scale
                } else {
                    term
                };
            }
        }
        Ok(sum)
    }

    /// Evaluate selected components' operand-weighted matrix polynomials at
    /// the source point. Component interpolation weights are applied by the
    /// caller. Shared roots are evaluated together for each row-point group.
    #[cfg(feature = "prover")]
    pub(super) fn source_contractions(
        &self,
        program: &ProgramShape,
        operands: &super::tensor::Operands,
        source_point: &[E],
        selected: &[bool],
    ) -> Result<Vec<E>> {
        if selected.len() != program.components.len() {
            return Err(matrix_error("component selection dimensions"));
        }
        let groups = self.prepared_groups()?;
        let (native_low, native_high) = operands.native.split_at(program.words());
        let (bit_low, bit_high) = operands.boolean.split_at(program.words());
        let (slots, slot_tail) = operands.slot.split_at(program.slots());
        let slot_scale = eq_index(slot_tail, 0);
        let mut sums = vec![E::ZERO; selected.len()];
        for (group, (word, high)) in [
            (native_low, native_high),
            (bit_low, bit_high),
            (&[][..], slots),
        ].into_iter().enumerate() {
            let root_span = tracing::info_span!("Inactive matrix root selection", group).entered();
            let matrices: Vec<_> = groups[group].iter()
                .filter(|matrix| selected[matrix.component]).collect();
            let roots: Vec<_> = matrices.iter().map(|matrix| matrix.root).collect();
            drop(root_span);
            let point = [&[][..], word, high, source_point, &[][..]];
            let values = if group == 1 && !roots.is_empty()
                && self.boolean_evaluation != ExperimentalBooleanMatrixEvaluation::SelectedRoots {
                // Validated local roots have uniform dimensions within a group.
                // A nonempty selected root therefore covers the entire plan point.
                let plan = self.boolean_level_plan.get().ok_or_else(|| matrix_error("Boolean level plan requires opt-in preparation"))?;
                let all = self.dag.evaluate_prover_levels(plan, &point,
                    self.boolean_evaluation == ExperimentalBooleanMatrixEvaluation::ParallelLevels)?;
                groups[group].iter().enumerate().filter(|(_, matrix)| selected[matrix.component]).map(|(index, _)| all[index]).collect()
            } else {
                self.dag.evaluate_prover_roots(&roots, &point)?
            };
            let _aggregation_span = tracing::info_span!("Inactive matrix aggregation", group).entered();
            for (matrix, value) in matrices.into_iter().zip(values) {
                let term = value * operands.scales[matrix.channel];
                sums[matrix.component] += if group == 2 {
                    term * operands.gamma[matrix.word] * slot_scale
                } else {
                    term
                };
            }
        }
        Ok(sums)
    }

    pub(super) fn fresh_scalar<F: super::protocol::Scalar>(
        &self,
        program: &ProgramShape,
        q: &TemplateClaim<F>,
    ) -> Result<F> {
        let groups = self.prepared_groups()?;
        let words = program.words();
        if q.operands.native.len() < words || q.operands.boolean.len() < words
            || q.operands.slot.len() < program.slots() {
            return Err(matrix_error("fresh operand dimensions"));
        }
        let (native_low, native_high) = q.operands.native.split_at(words);
        let (bit_low, bit_high) = q.operands.boolean.split_at(words);
        let (slots, tail) = q.operands.slot.split_at(program.slots());
        let slot_scale = eq_index(tail, 0);
        let components: Vec<_> = (0..program.components.len())
            .map(|component| eq_index(&q.z0, component) * eq_index(&q.z, component)).collect();
        let mut sum = F::ZERO;
        for (group, (word, high)) in [(native_low, native_high), (bit_low, bit_high), (&[][..], slots)]
            .into_iter().enumerate() {
            let roots: Vec<_> = groups[group].iter().map(|matrix| matrix.root).collect();
            let values = self.dag.evaluate_scalar_roots(&roots, &[&[], word, high, &q.u, &[]])?;
            for (matrix, value) in groups[group].iter().zip(values) {
                let term = value * components[matrix.component] * q.operands.scales[matrix.channel];
                sum += if group == 2 { term * q.operands.gamma[matrix.word] * slot_scale } else { term };
            }
        }
        Ok(sum)
    }
}

// The fixed ABI is 25 input and 25 output words. Each word reconstruction
// reuses the same seven-level source-axis tensor, shifted to its state's block.
fn fixed_keccak(
    dag: &mut Description,
    program: &ProgramShape,
    component: usize,
) -> Result<BTreeMap<(usize, usize), NodeId>> {
    let promotion = Program::word_promotion(dag, 3)?;
    let shape = vec![0, 0, program.slots(), 1 + program.input_bits as usize, 0];
    let mut roots = BTreeMap::new();
    if component != 0 {
        let value = dag.scalar(E::new(component as u64, 0));
        let root = dag.tensor(shape.clone(), vec![Patch::new(value, vec![0, 0, 0, 1, 0])])?;
        roots.insert((Channel::Right as usize, 1), root);
    }
    for (first, start) in [(2, super::keccak::INPUT), (27, super::keccak::OUTPUT)] {
        for word in 0..25 {
            let source_block = start / 64 + word;
            let root = dag.tensor(
                shape.clone(),
                vec![Patch::new(promotion, vec![0, 0, 0, source_block, 0])],
            )?;
            roots.insert((Channel::Right as usize, first + word), root);
        }
    }
    Ok(roots)
}

// Mul256 has one canonical native-word receipt: tag0, componentID, then the
// sixteen actual operand/product lanes checked by both native reductions.
fn fixed_mul256(
    dag: &mut Description,
    program: &ProgramShape,
    component: usize,
) -> Result<BTreeMap<(usize, usize), NodeId>> {
    let shape = vec![0, 0, program.slots(), 1 + program.input_bits as usize, 0];
    let mut roots = BTreeMap::new();
    let mut add = |word: usize, source: usize, value: E| -> Result<()> {
        let root = dag.append_sparse(shape.clone(), [(vec![0, 0, 0, source, 0], value)])?;
        roots.insert((Channel::Right as usize, word), root);
        Ok(())
    };
    if component != 0 { add(1, 1, E::new(component as u64, 0))?; }
    for lane in 0..16 { add(2 + lane, 2 * lane, E::ONE)?; }
    Ok(roots)
}

fn matrix_error(detail: &str) -> Error {
    Error::description_must_not_happen(format!("recursive matrix {detail}"))
}

#[derive(Clone)]
struct Support {
    empty: bool,
    maximum: [usize; 5],
    even_source: Option<usize>,
    odd_source: Option<usize>,
    boolean_coefficients: bool,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            empty: true,
            maximum: [0; 5],
            even_source: None,
            odd_source: None,
            boolean_coefficients: true,
        }
    }
}

fn extend_max(destination: &mut Option<usize>, value: Option<usize>) {
    if let Some(value) = value {
        *destination = Some(destination.map_or(value, |old| old.max(value)));
    }
}

fn support_summaries(dag: &Description, root: NodeId) -> Result<Vec<Support>> {
    let mut seen = vec![false; root.index() + 1];
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if seen[id.index()] {
            continue;
        }
        seen[id.index()] = true;
        if let Contents::Sum(patches) = &dag.definition(id)?.contents {
            pending.extend(
                patches
                    .iter()
                    .filter(|patch| patch.coefficient != [0, 0])
                    .map(|patch| patch.tensor),
            );
        }
    }
    let mut summaries = vec![Support::default(); root.index() + 1];
    for (id, node) in dag.definitions().take(root.index() + 1) {
        if !seen[id.index()] {
            continue;
        }
        let summary = match &node.contents {
            Contents::Scalar(value) => {
                if *value == [0, 0] {
                    Support::default()
                } else {
                    Support {
                        empty: false,
                        even_source: Some(0),
                        boolean_coefficients: *value == [1, 0],
                        ..Default::default()
                    }
                }
            }
            Contents::Sum(patches) => {
                let mut summary = Support::default();
                for patch in patches {
                    if patch.coefficient == [0, 0] {
                        continue;
                    }
                    let child = &summaries[patch.tensor.index()];
                    if child.empty {
                        continue;
                    }
                    let widths = dag.axis_bits(patch.tensor)?;
                    let origin: [usize; 5] =
                        std::array::from_fn(|axis| patch.offsets[axis] << widths[axis]);
                    summary.empty = false;
                    summary.boolean_coefficients &=
                        child.boolean_coefficients && patch.coefficient == [1, 0];
                    for axis in 0..5 {
                        summary.maximum[axis] =
                            summary.maximum[axis].max(origin[axis] + child.maximum[axis]);
                    }
                    let even = child.even_source.map(|x| x + origin[3]);
                    let odd = child.odd_source.map(|x| x + origin[3]);
                    if origin[3] & 1 == 0 {
                        extend_max(&mut summary.even_source, even);
                        extend_max(&mut summary.odd_source, odd);
                    } else {
                        extend_max(&mut summary.odd_source, even);
                        extend_max(&mut summary.even_source, odd);
                    }
                }
                summary
            }
        };
        summaries[id.index()] = summary;
    }
    Ok(summaries)
}

// Compare fixed subgraphs by definition, independent of their graph-local IDs.
fn same_definitions(
    left: &Description,
    right: &Description,
    mut pending: Vec<(NodeId, NodeId)>,
) -> Result<bool> {
    let mut seen = HashSet::new();
    while let Some((a, b)) = pending.pop() {
        if !seen.insert((a, b)) {
            continue;
        }
        let (a, b) = (left.definition(a)?, right.definition(b)?);
        if a.axis_bits != b.axis_bits {
            return Ok(false);
        }
        match (&a.contents, &b.contents) {
            (Contents::Scalar(a), Contents::Scalar(b)) if a == b => {}
            (Contents::Sum(a), Contents::Sum(b)) if a.len() == b.len() => {
                for (a, b) in a.iter().zip(b) {
                    if a.offsets != b.offsets || a.coefficient != b.coefficient {
                        return Ok(false);
                    }
                    pending.push((a.tensor, b.tensor));
                }
            }
            _ => return Ok(false),
        }
    }
    Ok(true)
}

struct GateBlock {
    row: usize,
    row_bits: usize,
    source: usize,
    source_bits: usize,
    entries: Vec<(Vec<usize>, E)>,
}

impl GateBlock {
    fn new(
        shape: [usize; 5],
        component: &Component,
        block: &SubcircuitBlock,
        rows: (u32, u8),
    ) -> Result<Self> {
        let bad_hint = || Error::description_must_not_happen("invalid DSL matrix patch".into());
        let first_word = block.first_word as usize;
        let log_words = usize::from(block.log_words);
        let length = 1usize.checked_shl(log_words as u32).ok_or_else(bad_hint)?;
        let prefix = component.boolean_words.map(|n| n as usize);
        let bit_view = component.view == View::Bit && prefix.is_none_or(|n| first_word < n);
        let (start, source_bits) = if bit_view {
            if prefix.is_some_and(|n| length > n - first_word) {
                return Err(bad_hint());
            }
            (first_word.checked_mul(64), 7 + log_words)
        } else {
            let prefix = prefix.unwrap_or(0);
            (
                prefix
                    .checked_mul(63)
                    .and_then(|p| p.checked_add(first_word)),
                1 + log_words,
            )
        };
        // Input column x occupies even index 2*x.
        let source = start.and_then(|x| x.checked_mul(2)).ok_or_else(bad_hint)?;
        let (row, row_bits) = (rows.0 as usize, rows.1 as usize);
        if row_bits > shape[1] + shape[2]
            || source_bits > shape[3]
            || row >= 1 << (shape[1] + shape[2])
            || source >= 1 << shape[3]
            || row % (1 << row_bits) != 0
            || source % (1 << source_bits) != 0
        {
            return Err(bad_hint());
        }
        Ok(Self {
            row,
            row_bits,
            source,
            source_bits,
            entries: Vec::new(),
        })
    }
}

// Place a known DSL primitive as a whole. Affine constants and bindings to
// the caller at different columns remain in the parent.
fn gate_matrix<'a>(
    dag: &mut Description,
    shape: [usize; 5],
    component: &Component,
    hints: impl Iterator<Item = (&'a SubcircuitBlock, (u32, u8))>,
    entries: Vec<(usize, usize, E)>,
) -> Result<NodeId> {
    let word_bits = shape[1];
    let mask = (1 << word_bits) - 1;
    let coords = |r: usize, x| vec![0, r & mask, r >> word_bits, x, 0];
    let mut boxes = hints
        .map(|(block, rows)| GateBlock::new(shape, component, block, rows))
        .collect::<Result<Vec<_>>>()?;
    if boxes.is_empty() {
        return dag.append_sparse(
            shape.to_vec(),
            entries.into_iter().map(|(r, x, v)| (coords(r, x), v)),
        );
    }
    boxes.sort_unstable_by_key(|b| b.row);
    if boxes
        .windows(2)
        .any(|p| p[0].row + (1 << p[0].row_bits) > p[1].row)
    {
        return Err(Error::description_must_not_happen(
            "overlapping DSL matrix row blocks".into(),
        ));
    }
    let mut residual = Vec::new();
    for (r, x, v) in entries {
        let end = boxes.partition_point(|block| block.row <= r);
        if let Some(block) = boxes[..end].last_mut()
            && x != 1
            && r - block.row < 1 << block.row_bits
            && x >= block.source
            && x - block.source < 1 << block.source_bits
        {
            block
                .entries
                .push((coords(r - block.row, x - block.source), v));
            continue;
        }
        residual.push((coords(r, x), v));
    }
    let mut patches = Vec::new();
    if !residual.is_empty() {
        let rest = dag.append_sparse(shape.to_vec(), residual)?;
        patches.push(Patch::new(rest, vec![0; 5]));
    }
    for block in boxes {
        if block.entries.is_empty() {
            continue;
        }
        let low = word_bits.min(block.row_bits);
        let high = block.row_bits - low;
        let child = dag.append_sparse(vec![0, low, high, block.source_bits, 0], block.entries)?;
        patches.push(Patch::new(
            child,
            vec![
                0,
                (block.row & mask) >> low,
                (block.row >> word_bits) >> high,
                block.source >> block.source_bits,
                0,
            ],
        ));
    }
    dag.tensor(shape.to_vec(), patches)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod validation_tests;
