//! Additive descriptions of tensors on binary cubes.
//!
//! Axis coordinates are little endian. A patch with child width `b` and block
//! index `s` occupies `[s * 2^b, (s + 1) * 2^b)` on that axis. Its multilinear
//! extension is the child's evaluation on the low coordinates multiplied by
//! the equality weight of `s` on the remaining coordinates.

use crate::{E, Error, Result};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeMap, HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

/// Index of a previously constructed tensor in one description.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(usize);

impl NodeId {
    pub fn index(self) -> usize {
        self.0
    }
}

/// An aligned, scaled occurrence of an earlier tensor. Overlapping occurrences add.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Patch {
    pub tensor: NodeId,
    /// Block index on each axis, measured in units of the child's axis length.
    pub offsets: Vec<usize>,
    pub coefficient: [u64; 2],
}

impl Patch {
    pub fn new(tensor: NodeId, offsets: Vec<usize>) -> Self {
        Self {
            tensor,
            offsets,
            coefficient: [1, 0],
        }
    }

    pub fn scaled(tensor: NodeId, offsets: Vec<usize>, coefficient: E) -> Self {
        Self {
            tensor,
            offsets,
            coefficient: [coefficient.c0, coefficient.c1],
        }
    }

    fn value(&self) -> E {
        E::new(self.coefficient[0], self.coefficient[1])
    }
}

/// A tensor is a scalar leaf or an additive list of aligned child occurrences.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Contents {
    Scalar([u64; 2]),
    Sum(Vec<Patch>),
}

/// One immutable tensor definition in construction order.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Node {
    pub axis_bits: Vec<usize>,
    pub contents: Contents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Suffix {
    axis: usize,
    low: usize,
    high: usize,
    block: usize,
}

#[derive(Clone, Debug)]
struct NativePatch {
    child: usize,
    coefficient: E,
    factors: Vec<Suffix>,
}

#[derive(Clone, Debug)]
enum NativeNode {
    Constant(E),
    Alias(usize),
    Split {
        zero: usize,
        one: usize,
        axis: usize,
        bit: usize,
    },
    Sum(Vec<NativePatch>),
}

/// Private, graph-derived topology and factor occurrences for one immutable root group.
/// Numeric weights and values are deliberately absent from this cache.
#[cfg(feature = "prover")]
#[derive(Clone, Debug)]
pub(crate) struct NativeLevelPlan {
    roots: Vec<NodeId>,
    ids: Vec<usize>,
    offsets: Vec<usize>,
    last: Option<usize>,
    suffixes: Vec<Suffix>,
    factor_starts: Vec<usize>,
    factor_ids: Vec<usize>,
}

#[cfg(feature = "prover")]
impl NativeLevelPlan {
    pub(crate) fn statistics(&self) -> [usize; 7] {
        [self.roots.len(), self.ids.len(), self.offsets.len() - 1,
            self.offsets.windows(2).map(|v| v[1] - v[0]).max().unwrap_or(0),
            self.suffixes.len(), self.factor_ids.len(),
            std::mem::size_of::<Self>()
                + self.roots.capacity() * std::mem::size_of::<NodeId>()
                + (self.ids.capacity() + self.offsets.capacity() + self.factor_starts.capacity()
                    + self.factor_ids.capacity()) * std::mem::size_of::<usize>()
                + self.suffixes.capacity() * std::mem::size_of::<Suffix>()]
    }
}

/// A fixed-rank acyclic tensor description. Node contents are immutable, so a
/// valid description stays valid when more tensors are appended.
#[derive(Clone, Debug, Serialize)]
pub struct Description {
    rank: usize,
    nodes: Vec<Node>,
    #[serde(skip)]
    intern: HashMap<u64, Vec<NodeId>>,
    #[serde(skip)]
    native: Vec<NativeNode>,
}

impl<'de> Deserialize<'de> for Description {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Encoded {
            rank: usize,
            nodes: Vec<Node>,
        }
        let Encoded { rank, nodes } = Encoded::deserialize(deserializer)?;
        let mut description = Self {
            rank,
            nodes,
            intern: HashMap::new(),
            native: Vec::new(),
        };
        description.validate().map_err(serde::de::Error::custom)?;
        for (id, node) in description.nodes.iter().enumerate() {
            description
                .intern
                .entry(node_hash(node))
                .or_default()
                .push(NodeId(id));
        }
        description.native = description
            .nodes
            .iter()
            .map(|node| description.compile_native(node))
            .collect();
        Ok(description)
    }
}

fn node_hash(node: &Node) -> u64 {
    let mut hasher = DefaultHasher::new();
    node.hash(&mut hasher);
    hasher.finish()
}

fn invalid(detail: &str) -> Error {
    Error::description_must_not_happen(format!("recursive tensor {detail}"))
}

// Both implementations use K[y]/(y² + x y + 1), with
// K = GF(2)[x]/(x⁶⁴ + x⁴ + x³ + x + 1), in the same (c0,c1) basis.
// The verifier keeps its portable scalar; the prover can use compiled field kernels.
trait RootScalar:
    Copy + PartialEq + std::ops::Add<Output = Self> + std::ops::Mul<Output = Self> + std::iter::Sum
{
    const ZERO: Self;
    const ONE: Self;
    fn coefficient(value: E) -> Self;
}

impl RootScalar for E {
    const ZERO: Self = E::ZERO;
    const ONE: Self = E::ONE;
    fn coefficient(value: E) -> Self {
        value
    }
}

#[cfg(feature = "prover")]
impl RootScalar for primitives::field::F128 {
    const ZERO: Self = primitives::field::F128::ZERO;
    const ONE: Self = primitives::field::F128::ONE;
    fn coefficient(value: E) -> Self {
        Self::new(value.c0, value.c1)
    }
}

impl Description {
    pub fn new(rank: usize) -> Self {
        Self {
            rank,
            nodes: Vec::new(),
            intern: HashMap::new(),
            native: Vec::new(),
        }
    }

    pub fn rank(&self) -> usize {
        self.rank
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn patch_count(&self) -> usize {
        self.nodes
            .iter()
            .map(|node| match &node.contents {
                Contents::Scalar(_) => 0,
                Contents::Sum(patches) => patches.len(),
            })
            .sum()
    }

    /// A single field coefficient with zero coordinate bits on every axis.
    pub fn scalar(&mut self, value: E) -> NodeId {
        self.intern_node(Node {
            axis_bits: vec![0; self.rank],
            contents: Contents::Scalar([value.c0, value.c1]),
        })
    }

    /// Construct a tensor as the sum of aligned occurrences of earlier tensors.
    /// An empty patch list gives the zero tensor of the requested shape.
    pub fn tensor(&mut self, axis_bits: Vec<usize>, patches: Vec<Patch>) -> Result<NodeId> {
        let node = Node {
            axis_bits,
            contents: Contents::Sum(patches),
        };
        self.validate_node(self.nodes.len(), &node)?;
        Ok(self.intern_node(node))
    }

    fn intern_node(&mut self, node: Node) -> NodeId {
        let hash = node_hash(&node);
        if let Some(bucket) = self.intern.get(&hash) {
            if let Some(&id) = bucket.iter().find(|id| self.nodes[id.0] == node) {
                return id;
            }
        }
        let id = NodeId(self.nodes.len());
        self.native.push(self.compile_native(&node));
        self.nodes.push(node);
        self.intern.entry(hash).or_default().push(id);
        id
    }

    fn compile_native(&self, node: &Node) -> NativeNode {
        let Contents::Sum(patches) = &node.contents else {
            let Contents::Scalar([lo, hi]) = node.contents else {
                unreachable!()
            };
            return NativeNode::Constant(E::new(lo, hi));
        };
        let edges: Vec<_> = patches
            .iter()
            .map(|patch| {
                let child = &self.nodes[patch.tensor.0];
                let factors = node
                    .axis_bits
                    .iter()
                    .zip(&child.axis_bits)
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(axis, (&high, &low))| Suffix {
                        axis,
                        low,
                        high,
                        block: patch.offsets[axis],
                    })
                    .collect();
                NativePatch {
                    child: patch.tensor.0,
                    coefficient: patch.value(),
                    factors,
                }
            })
            .collect();
        if let [zero, one] = edges.as_slice() {
            if zero.coefficient == E::ONE && one.coefficient == E::ONE {
                if let ([a], [b]) = (zero.factors.as_slice(), one.factors.as_slice()) {
                    if a.axis == b.axis
                        && a.low == b.low
                        && a.high == b.high
                        && a.high == a.low + 1
                        && a.block == 0
                        && b.block == 1
                    {
                        if zero.child == one.child {
                            return NativeNode::Alias(zero.child);
                        }
                        return NativeNode::Split {
                            zero: zero.child,
                            one: one.child,
                            axis: a.axis,
                            bit: a.low,
                        };
                    }
                }
            }
        }
        if let [edge] = edges.as_slice() {
            if edge.factors.is_empty() && edge.coefficient == E::ONE {
                return NativeNode::Alias(edge.child);
            }
        }
        NativeNode::Sum(edges)
    }

    /// Build a description by bisecting sparse entries along their widest axes.
    /// Identical aligned blocks share the same node, including across append calls.
    pub fn from_sparse(
        axis_bits: Vec<usize>,
        entries: impl IntoIterator<Item = (Vec<usize>, E)>,
    ) -> Result<(Self, NodeId)> {
        let mut description = Self::new(axis_bits.len());
        let root = description.append_sparse(axis_bits, entries)?;
        Ok((description, root))
    }

    pub fn append_sparse(
        &mut self,
        axis_bits: Vec<usize>,
        entries: impl IntoIterator<Item = (Vec<usize>, E)>,
    ) -> Result<NodeId> {
        if axis_bits.len() != self.rank || axis_bits.iter().any(|&b| b >= usize::BITS as usize) {
            return Err(invalid("axis widths"));
        }
        let mut combined = BTreeMap::new();
        for (indices, value) in entries {
            if indices.len() != self.rank
                || indices
                    .iter()
                    .zip(&axis_bits)
                    .any(|(&i, &b)| i >= 1usize << b)
            {
                return Err(invalid("sparse coordinates"));
            }
            *combined.entry(indices).or_insert(E::ZERO) += value;
        }
        let entries = combined
            .into_iter()
            .filter(|(_, value)| *value != E::ZERO)
            .collect();
        Ok(self.sparse_node(axis_bits, entries))
    }

    fn sparse_node(&mut self, mut widths: Vec<usize>, entries: Vec<(Vec<usize>, E)>) -> NodeId {
        if entries.is_empty() {
            return self.intern_node(Node {
                axis_bits: widths,
                contents: Contents::Sum(Vec::new()),
            });
        }
        if entries.len() == 1 {
            let (indices, value) = entries.into_iter().next().unwrap();
            let scalar = self.scalar(value);
            if widths.iter().all(|&width| width == 0) {
                return scalar;
            }
            return self.intern_node(Node {
                axis_bits: widths,
                contents: Contents::Sum(vec![Patch::new(scalar, indices)]),
            });
        }
        let Some(axis) = (0..self.rank)
            .filter(|&i| widths[i] > 0)
            .max_by_key(|&i| widths[i])
        else {
            return self.scalar(entries[0].1);
        };
        let parent_widths = widths.clone();
        widths[axis] -= 1;
        let half = 1usize << widths[axis];
        let mut halves = [Vec::new(), Vec::new()];
        for (mut indices, value) in entries {
            let side = usize::from(indices[axis] >= half);
            indices[axis] %= half;
            halves[side].push((indices, value));
        }
        let mut patches = Vec::new();
        for (side, entries) in halves.into_iter().enumerate() {
            if entries.is_empty() {
                continue;
            }
            let child = self.sparse_node(widths.clone(), entries);
            let mut offsets = vec![0; self.rank];
            offsets[axis] = side;
            patches.push(Patch::new(child, offsets));
        }
        self.intern_node(Node {
            axis_bits: parent_widths,
            contents: Contents::Sum(patches),
        })
    }

    pub fn axis_bits(&self, tensor: NodeId) -> Result<&[usize]> {
        Ok(&self.node(tensor)?.axis_bits)
    }

    /// Inspect a definition without permitting mutation of the validated graph.
    pub fn definition(&self, tensor: NodeId) -> Result<&Node> {
        self.node(tensor)
    }

    /// Read immutable definitions in construction order with their graph-local IDs.
    pub fn definitions(&self) -> impl ExactSizeIterator<Item = (NodeId, &Node)> {
        self.nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (NodeId(index), node))
    }

    /// Check rank, address widths, backward references, and admissible subsets.
    pub fn validate(&self) -> Result<()> {
        for (id, node) in self.nodes.iter().enumerate() {
            self.validate_node(id, node)?;
        }
        Ok(())
    }

    fn node(&self, tensor: NodeId) -> Result<&Node> {
        self.nodes
            .get(tensor.0)
            .ok_or_else(|| invalid("node index"))
    }

    fn validate_node(&self, id: usize, node: &Node) -> Result<()> {
        if node.axis_bits.len() != self.rank
            || node.axis_bits.iter().any(|&b| b >= usize::BITS as usize)
        {
            return Err(invalid("axis widths"));
        }
        match &node.contents {
            Contents::Scalar(_) if node.axis_bits.iter().any(|&b| b != 0) => {
                Err(invalid("scalar shape"))
            }
            Contents::Scalar(_) => Ok(()),
            Contents::Sum(patches) => {
                for patch in patches {
                    if patch.tensor.0 >= id || patch.offsets.len() != self.rank {
                        return Err(invalid("patch reference or rank"));
                    }
                    let child = self.node(patch.tensor)?;
                    for ((&parent_bits, &child_bits), &offset) in node
                        .axis_bits
                        .iter()
                        .zip(&child.axis_bits)
                        .zip(&patch.offsets)
                    {
                        if child_bits > parent_bits
                            || offset >= 1usize << (parent_bits - child_bits)
                        {
                            return Err(invalid("patch bounds"));
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// Evaluate a tensor's multilinear extension. Each reachable node is evaluated
    /// once, independently of how many paths reference it. No dense cube is built.
    pub fn evaluate(&self, tensor: NodeId, point: &[&[E]]) -> Result<E> {
        let root = self.node(tensor)?;
        if point.len() != self.rank
            || point
                .iter()
                .zip(&root.axis_bits)
                .any(|(p, &bits)| p.len() != bits)
        {
            return Err(invalid("evaluation point dimensions"));
        }
        Ok(self.evaluate_roots(&[tensor], point)?[0])
    }

    /// Evaluate several roots at common axis prefixes, sharing node values and
    /// suffix equality factors. Points must cover the largest root on each axis.
    pub fn evaluate_roots(&self, roots: &[NodeId], point: &[&[E]]) -> Result<Vec<E>> {
        self.evaluate_roots_with(roots, point)
    }

    /// The identical compiled traversal using the prover's field arithmetic.
    /// Limb conversion preserves the public field basis; graph/key data is untouched.
    #[cfg(feature = "prover")]
    pub(crate) fn evaluate_prover_roots(&self, roots: &[NodeId], point: &[&[E]]) -> Result<Vec<E>> {
        use primitives::field::F128;
        let conversion_span = tracing::info_span!("Inactive graph point conversion").entered();
        let points: Vec<Vec<_>> = point
            .iter()
            .map(|axis| {
                axis.iter()
                    .map(|value| F128::new(value.c0, value.c1))
                    .collect()
            })
            .collect();
        let refs: Vec<_> = points.iter().map(Vec::as_slice).collect();
        drop(conversion_span);
        Ok(self
            .evaluate_roots_with(roots, &refs)?
            .into_iter()
            .map(|value: F128| E::new(value.c0, value.c1))
            .collect())
    }

    /// Derive only structural data from the validated native graph. Callers retain
    /// this privately alongside the same immutable description and root directory.
    #[cfg(feature = "prover")]
    pub(crate) fn native_level_plan(&self, roots: &[NodeId]) -> Result<NativeLevelPlan> {
        for &root in roots { self.node(root)?; }
        let last = roots.iter().map(|id| id.0).max();
        let size = last.map_or(Ok(0), |id| id.checked_add(1).ok_or_else(|| invalid("plan size")))?;
        let mut reachable = vec![false; size];
        for root in roots { reachable[root.0] = true; }
        for id in (0..size).rev() {
            if !reachable[id] { continue; }
            match &self.native[id] {
                NativeNode::Constant(_) => {},
                NativeNode::Alias(child) => reachable[*child] = true,
                NativeNode::Split { zero, one, .. } => { reachable[*zero] = true; reachable[*one] = true; },
                NativeNode::Sum(edges) => for edge in edges { reachable[edge.child] = true; },
            }
        }
        let mut levels = vec![0usize; size];
        let mut counts = Vec::<usize>::new();
        let mut suffixes = Vec::new();
        let mut suffix_ids = HashMap::new();
        let mut factor_starts = Vec::with_capacity(size.checked_add(1).ok_or_else(|| invalid("plan size"))?);
        let mut factor_ids = Vec::new();
        for id in 0..size {
            factor_starts.push(factor_ids.len());
            if !reachable[id] { continue; }
            let child_level = match &self.native[id] {
                NativeNode::Constant(_) => None,
                NativeNode::Alias(child) => Some(levels[*child]),
                NativeNode::Split { zero, one, .. } => Some(levels[*zero].max(levels[*one])),
                NativeNode::Sum(edges) => {
                    for edge in edges {
                        for suffix in &edge.factors {
                            let next = suffixes.len();
                            let index = *suffix_ids.entry(*suffix).or_insert_with(|| { suffixes.push(*suffix); next });
                            factor_ids.push(index);
                        }
                    }
                    edges.iter().map(|edge| levels[edge.child]).max()
                },
            };
            let level = child_level.map_or(Ok(0), |n| n.checked_add(1).ok_or_else(|| invalid("plan level")))?;
            levels[id] = level;
            counts.resize(counts.len().max(level + 1), 0);
            counts[level] += 1;
        }
        factor_starts.push(factor_ids.len());
        let mut offsets = vec![0usize];
        for count in counts { offsets.push(offsets.last().unwrap().checked_add(count).ok_or_else(|| invalid("plan levels"))?); }
        let mut ids = vec![0; *offsets.last().unwrap()];
        let mut cursors = offsets.clone();
        for id in 0..size {
            if reachable[id] { let level = levels[id]; ids[cursors[level]] = id; cursors[level] += 1; }
        }
        Ok(NativeLevelPlan { roots: roots.to_vec(), ids, offsets, last, suffixes, factor_starts, factor_ids })
    }

    /// Exact native arithmetic on a structural level plan. Dispatch occurs only
    /// inside a level; all child values and fresh factors are read-only there.
    /// This must not be called from an outer parallel pool task.
    #[cfg(feature = "prover")]
    pub(crate) fn evaluate_prover_levels(
        &self, plan: &NativeLevelPlan, point: &[&[E]], parallel_levels: bool,
    ) -> Result<Vec<E>> {
        use primitives::field::F128;
        let _wall = tracing::info_span!("Boolean matrix level evaluation", parallel_levels).entered();
        let validation = tracing::info_span!("Graph root validation").entered();
        if point.len() != self.rank { return Err(invalid("evaluation point rank")); }
        for &root in &plan.roots {
            if self.axis_bits(root)?.iter().zip(point).any(|(&bits, p)| bits > p.len()) {
                return Err(invalid("evaluation point dimensions"));
            }
        }
        let Some(last) = plan.last else { return Ok(Vec::new()); };
        drop(validation);
        let preparation = tracing::info_span!("Boolean matrix factor preparation").entered();
        let points: Vec<Vec<F128>> = point.iter().map(|axis| axis.iter().map(|v| F128::new(v.c0, v.c1)).collect()).collect();
        let factors: Vec<_> = plan.suffixes.iter().map(|factor| {
            if factor.high == factor.low + 1 {
                let r = points[factor.axis][factor.low];
                if factor.block == 0 { F128::ONE + r } else { r }
            } else {
                points[factor.axis][factor.low..factor.high].iter().enumerate().fold(F128::ONE, |value, (bit, &r)|
                    value * if factor.block >> bit & 1 == 0 { F128::ONE + r } else { r })
            }
        }).collect();
        drop(preparation);
        let allocation = tracing::info_span!("Graph values allocation").entered();
        let mut values = vec![F128::ZERO; last + 1];
        drop(allocation);
        for (level, range) in plan.offsets.windows(2).enumerate() {
            let ids = &plan.ids[range[0]..range[1]];
            let evaluation = tracing::info_span!("Boolean matrix level nodes", level, nodes = ids.len()).entered();
            let evaluate = |index: usize| {
                let id = ids[index];
                match &self.native[id] {
                    NativeNode::Constant(value) => F128::new(value.c0, value.c1),
                    NativeNode::Alias(child) => values[*child],
                    NativeNode::Split { zero, one, axis, bit } => values[*zero] + (values[*zero] + values[*one]) * points[*axis][*bit],
                    NativeNode::Sum(edges) => {
                        let factor_ids = &plan.factor_ids[plan.factor_starts[id]..plan.factor_starts[id + 1]];
                        let mut cursor = 0;
                        edges.iter().map(|edge| {
                            let mut value = values[edge.child];
                            if edge.coefficient != E::ONE { value = value * F128::new(edge.coefficient.c0, edge.coefficient.c1); }
                            for _ in &edge.factors {
                                let weight = factors[factor_ids[cursor]]; cursor += 1;
                                value = if value == F128::ONE { weight } else { value * weight };
                            }
                            value
                        }).sum()
                    },
                }
            };
            let results = if parallel_levels && ids.len() >= 96 { parallel::map_collect(ids.len(), evaluate) }
                else { (0..ids.len()).map(evaluate).collect() };
            drop(evaluation);
            let _scatter = tracing::info_span!("Boolean matrix level scatter", level).entered();
            for (&id, value) in ids.iter().zip(results) { values[id] = value; }
        }
        Ok(plan.roots.iter().map(|root| { let v = values[root.0]; E::new(v.c0, v.c1) }).collect())
    }

    fn evaluate_roots_with<F: RootScalar>(
        &self,
        roots: &[NodeId],
        point: &[&[F]],
    ) -> Result<Vec<F>> {
        #[cfg(feature = "prover")]
        let validation_span = tracing::info_span!("Graph root validation").entered();
        if point.len() != self.rank {
            return Err(invalid("evaluation point rank"));
        }
        for &root in roots {
            if self
                .axis_bits(root)?
                .iter()
                .zip(point)
                .any(|(&bits, p)| bits > p.len())
            {
                return Err(invalid("evaluation point dimensions"));
            }
        }
        let Some(last) = roots.iter().map(|id| id.0).max() else {
            return Ok(Vec::new());
        };
        #[cfg(feature = "prover")]
        drop(validation_span);
        #[cfg(feature = "prover")]
        let reachability_span = tracing::info_span!("Graph reachability").entered();
        let mut reachable = vec![false; last + 1];
        for root in roots {
            reachable[root.0] = true;
        }
        for id in (0..=last).rev() {
            if !reachable[id] {
                continue;
            }
            match &self.native[id] {
                NativeNode::Constant(_) => {}
                NativeNode::Alias(child) => reachable[*child] = true,
                NativeNode::Split { zero, one, .. } => {
                    reachable[*zero] = true;
                    reachable[*one] = true;
                }
                NativeNode::Sum(edges) => {
                    for edge in edges {
                        reachable[edge.child] = true;
                    }
                }
            }
        }
        #[cfg(feature = "prover")]
        drop(reachability_span);
        #[cfg(feature = "prover")]
        let allocation_span = tracing::info_span!("Graph values allocation").entered();
        let mut factors = HashMap::new();
        let mut values = vec![F::ZERO; last + 1];
        #[cfg(feature = "prover")]
        drop(allocation_span);
        #[cfg(feature = "prover")]
        let evaluation_span = tracing::info_span!("Graph node evaluation").entered();
        for id in 0..=last {
            if !reachable[id] {
                continue;
            }
            values[id] = match &self.native[id] {
                NativeNode::Constant(value) => F::coefficient(*value),
                NativeNode::Alias(child) => values[*child],
                NativeNode::Split {
                    zero,
                    one,
                    axis,
                    bit,
                } => values[*zero] + (values[*zero] + values[*one]) * point[*axis][*bit],
                NativeNode::Sum(edges) => edges
                    .iter()
                    .map(|edge| {
                        let mut value = values[edge.child];
                        if edge.coefficient != E::ONE {
                            value = value * F::coefficient(edge.coefficient);
                        }
                        for factor in &edge.factors {
                            let weight = if factor.high == factor.low + 1 {
                                let r = point[factor.axis][factor.low];
                                if factor.block == 0 { F::ONE + r } else { r }
                            } else {
                                *factors.entry(*factor).or_insert_with(|| {
                                    point[factor.axis][factor.low..factor.high]
                                        .iter()
                                        .enumerate()
                                        .fold(F::ONE, |value, (bit, &r)| {
                                            value
                                                * if factor.block >> bit & 1 == 0 {
                                                    F::ONE + r
                                                } else {
                                                    r
                                                }
                                        })
                                })
                            };
                            value = if value == F::ONE {
                                weight
                            } else {
                                value * weight
                            };
                        }
                        value
                    })
                    .sum(),
            };
        }
        #[cfg(feature = "prover")]
        drop(evaluation_span);
        Ok(roots.iter().map(|root| values[root.0]).collect())
    }

    /// Evaluate roots with caller-supplied suffix equality weights. The callback
    /// receives (axis, child width, parent width, block index). All roots use
    /// common coordinate prefixes, as in evaluate_roots.
    pub fn evaluate_with(
        &self,
        roots: &[NodeId],
        mut suffix_weight: impl FnMut(usize, usize, usize, usize) -> E,
    ) -> Result<Vec<E>> {
        for &root in roots {
            self.node(root)?;
        }
        let Some(last) = roots.iter().map(|id| id.0).max() else {
            return Ok(Vec::new());
        };
        let mut reachable = vec![false; last + 1];
        for root in roots {
            reachable[root.0] = true;
        }
        for id in (0..=last).rev() {
            if !reachable[id] {
                continue;
            }
            if let Contents::Sum(patches) = &self.nodes[id].contents {
                for patch in patches {
                    reachable[patch.tensor.0] = true;
                }
            }
        }
        let mut values = vec![E::ZERO; last + 1];
        for id in 0..=last {
            if !reachable[id] {
                continue;
            }
            let node = &self.nodes[id];
            values[id] = match &node.contents {
                Contents::Scalar([lo, hi]) => E::new(*lo, *hi),
                Contents::Sum(patches) => patches
                    .iter()
                    .map(|patch| {
                        let child = &self.nodes[patch.tensor.0];
                        let mut weight = patch.value();
                        for axis in 0..self.rank {
                            weight *= suffix_weight(
                                axis,
                                child.axis_bits[axis],
                                node.axis_bits[axis],
                                patch.offsets[axis],
                            );
                        }
                        weight * values[patch.tensor.0]
                    })
                    .sum(),
            };
        }
        Ok(roots.iter().map(|id| values[id.0]).collect())
    }

    /// Evaluate the same graph over the execution verifier's scalar algebra.
    /// This keeps symbolic extraction on the authored DAG without expanding it.
    pub(crate) fn evaluate_scalar_roots<F: crate::verifier::protocol::Scalar>(
        &self,
        roots: &[NodeId],
        point: &[&[F]],
    ) -> Result<Vec<F>> {
        if point.len() != self.rank {
            return Err(invalid("evaluation point rank"));
        }
        for &root in roots {
            if self.axis_bits(root)?.iter().zip(point).any(|(&bits, p)| bits > p.len()) {
                return Err(invalid("evaluation point dimensions"));
            }
        }
        let Some(last) = roots.iter().map(|id| id.0).max() else { return Ok(vec![]) };
        let mut reachable = vec![false; last + 1];
        for root in roots { reachable[root.0] = true; }
        for id in (0..=last).rev() {
            if reachable[id] && let Contents::Sum(patches) = &self.nodes[id].contents {
                for patch in patches { reachable[patch.tensor.0] = true; }
            }
        }
        let mut suffixes = std::collections::HashMap::new();
        let mut values = vec![F::ZERO; last + 1];
        for id in 0..=last {
            if !reachable[id] { continue }
            let node = &self.nodes[id];
            values[id] = match &node.contents {
                Contents::Scalar([lo, hi]) => F::constant(E::new(*lo, *hi)),
                Contents::Sum(patches) => {
                    let mut sum = F::ZERO;
                    for patch in patches {
                        let child = &self.nodes[patch.tensor.0];
                        let mut weight = F::constant(patch.value());
                        for axis in 0..self.rank {
                            let low = child.axis_bits[axis];
                            let high = node.axis_bits[axis];
                            let block = patch.offsets[axis];
                            let factor = *suffixes.entry((axis, low, high, block)).or_insert_with(|| {
                                (low..high).fold(F::ONE, |value, bit| {
                                    value * if block >> (bit - low) & 1 == 1 {
                                        point[axis][bit]
                                    } else { F::ONE + point[axis][bit] }
                                })
                            });
                            weight *= factor;
                        }
                        sum += weight * values[patch.tensor.0];
                    }
                    sum
                }
            };
        }
        Ok(roots.iter().map(|root| values[root.0]).collect())
    }

    /// Read a coefficient at integer coordinates, using the same compact DAG.
    pub fn coefficient(&self, tensor: NodeId, indices: &[usize]) -> Result<E> {
        let widths = self.axis_bits(tensor)?;
        if indices.len() != self.rank || indices.iter().zip(widths).any(|(&i, &b)| i >= 1usize << b)
        {
            return Err(invalid("coefficient coordinates"));
        }
        let point: Vec<Vec<E>> = indices
            .iter()
            .zip(widths)
            .map(|(&index, &bits)| {
                (0..bits)
                    .map(|b| E::new(((index >> b) & 1) as u64, 0))
                    .collect()
            })
            .collect();
        self.evaluate(tensor, &point.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    /// Expand nonzero entries for comparison or sparse consumers. Equal coordinates
    /// are combined, including cancellation. Expansion visits patch occurrences.
    pub fn sparse_entries(&self, tensor: NodeId) -> Result<Vec<(Vec<usize>, E)>> {
        self.node(tensor)?;
        let mut entries = BTreeMap::new();
        let mut pending = vec![(tensor, vec![0; self.rank], E::ONE)];
        while let Some((id, origin, scale)) = pending.pop() {
            if scale == E::ZERO {
                continue;
            }
            match &self.nodes[id.0].contents {
                Contents::Scalar([lo, hi]) => {
                    *entries.entry(origin).or_insert(E::ZERO) += scale * E::new(*lo, *hi);
                }
                Contents::Sum(patches) => {
                    for patch in patches {
                        let child = &self.nodes[patch.tensor.0];
                        let start = origin
                            .iter()
                            .zip(&patch.offsets)
                            .zip(&child.axis_bits)
                            .map(|((&origin, &offset), &bits)| origin + (offset << bits))
                            .collect();
                        pending.push((patch.tensor, start, scale * patch.value()));
                    }
                }
            }
        }
        Ok(entries
            .into_iter()
            .filter(|(_, value)| *value != E::ZERO)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "prover")]
    #[test]
    fn fast_prover_scalar_preserves_the_full_field_basis() {
        use primitives::field::F128;
        let basis = |i| if i < 64 { E::new(1u64 << i, 0) } else { E::new(0, 1u64 << (i - 64)) };
        let native = |value: E| F128::new(value.c0, value.c1);
        for left in 0..128 {
            for right in 0..128 {
                let (a, b) = (basis(left), basis(right));
                let expected = a * b;
                let actual = native(a) * native(b);
                assert_eq!([actual.c0, actual.c1], [expected.c0, expected.c1]);
            }
        }
    }

    fn eq(point: &[E], index: usize) -> E {
        point
            .iter()
            .enumerate()
            .map(
                |(bit, &r)| {
                    if index >> bit & 1 == 0 { E::ONE + r } else { r }
                },
            )
            .product()
    }

    #[test]
    fn nested_overlapping_patches_match_explicit_coefficients() -> Result<()> {
        let mut d = Description::new(3);
        let one = d.scalar(E::ONE);
        let a = E::new(9, 17);
        let b = E::new(25, 8);
        let small = d.tensor(
            vec![1, 0, 1],
            vec![
                Patch::scaled(one, vec![0, 0, 1], a),
                Patch::scaled(one, vec![1, 0, 0], b),
            ],
        )?;
        let root = d.tensor(
            vec![2, 2, 2],
            vec![
                Patch::new(small, vec![1, 2, 0]),
                Patch::scaled(small, vec![0, 1, 1], b),
                Patch::scaled(one, vec![2, 2, 1], a), // cancels one expanded occurrence
            ],
        )?;
        let expected = vec![
            (vec![0, 1, 3], a * b),
            (vec![1, 1, 2], b * b),
            (vec![3, 2, 0], b),
        ];
        assert_eq!(d.sparse_entries(root)?, expected);
        let points = [
            vec![E::new(13, 5), E::new(0, 11)],
            vec![E::new(7, 3), E::new(19, 4)],
            vec![E::new(2, 8), E::new(15, 1)],
        ];
        let p: Vec<_> = points.iter().map(Vec::as_slice).collect();
        let value: E = expected
            .iter()
            .map(|(indices, value)| {
                *value * p.iter().zip(indices).map(|(r, &i)| eq(r, i)).product::<E>()
            })
            .sum();
        assert_eq!(d.evaluate(root, &p)?, value);
        for x in 0..4 {
            for y in 0..4 {
                for z in 0..4 {
                    let actual = d.coefficient(root, &[x, y, z])?;
                    let expected = expected
                        .iter()
                        .find(|(i, _)| *i == vec![x, y, z])
                        .map_or(E::ZERO, |(_, v)| *v);
                    assert_eq!(actual, expected);
                }
            }
        }
        let restored: Description = serde_json::from_slice(&serde_json::to_vec(&d)?)?;
        assert_eq!(restored.evaluate(root, &p)?, value);
        Ok(())
    }

    #[test]
    fn sparse_factoring_shares_diagonal_blocks_across_roots() -> Result<()> {
        let bits = 10;
        let entries = || (0..1usize << bits).map(|i| (vec![i, i], E::ONE));
        let (mut d, root) = Description::from_sparse(vec![bits; 2], entries())?;
        assert!(d.node_count() <= 3 * bits + 1);
        let count = d.node_count();
        assert_eq!(d.append_sparse(vec![bits; 2], entries())?, root);
        assert_eq!(d.node_count(), count);
        let scalar = d.scalar(E::new(7, 2));
        let p = [vec![E::new(19, 3); bits], vec![E::new(29, 5); bits]];
        let expected: E = p[0]
            .iter()
            .zip(&p[1])
            .map(|(&x, &y)| (E::ONE + x) * (E::ONE + y) + x * y)
            .product();
        let values = d.evaluate_roots(&[root, scalar, root], &[&p[0], &p[1]])?;
        assert_eq!(values, [expected, E::new(7, 2), expected]);
        Ok(())
    }

    #[test]
    fn equal_dyadic_halves_are_independent_of_the_added_coordinate() -> Result<()> {
        let mut description = Description::new(1);
        let value = E::new(7, 19);
        let scalar = description.scalar(value);
        let half = description.tensor(vec![1], vec![Patch::new(scalar, vec![1])])?;
        let root = description.tensor(
            vec![2],
            vec![Patch::new(half, vec![0]), Patch::new(half, vec![1])],
        )?;
        for high in [E::ZERO, E::ONE, E::new(11, 17)] {
            let low = E::new(23, 29);
            assert_eq!(description.evaluate(root, &[&[low, high]])?, value * low);
        }
        Ok(())
    }

    #[test]
    fn singleton_sparse_subtrees_use_one_patch() -> Result<()> {
        let value = E::new(37, 9);
        let (description, root) =
            Description::from_sparse(vec![18, 20], [(vec![12345, 900001], value)])?;
        assert_eq!(description.node_count(), 2);
        assert_eq!(description.patch_count(), 1);
        let point = [vec![E::new(13, 5); 18], vec![E::new(19, 7); 20]];
        assert_eq!(
            description.evaluate(root, &[&point[0], &point[1]])?,
            value * eq(&point[0], 12345) * eq(&point[1], 900001)
        );
        Ok(())
    }

    #[test]
    fn hash_collisions_still_compare_full_node_definitions() {
        let mut description = Description::new(1);
        let first = description.scalar(E::ONE);
        let second_node = Node {
            axis_bits: vec![0],
            contents: Contents::Scalar([7, 3]),
        };
        // Put an unrelated node in the candidate's hash bucket to simulate a collision.
        description
            .intern
            .entry(node_hash(&second_node))
            .or_default()
            .push(first);
        let second = description.intern_node(second_node.clone());
        assert_ne!(first, second);
        assert_eq!(description.intern_node(second_node), second);
        assert_eq!(description.node_count(), 2);
    }

    #[test]
    fn sparse_duplicates_add_and_cancellations_leave_zero() -> Result<()> {
        let x = E::new(71, 8);
        let (d, root) = Description::from_sparse(
            vec![2, 1],
            [(vec![1, 0], x), (vec![1, 0], x), (vec![2, 1], x)],
        )?;
        assert_eq!(d.sparse_entries(root)?, [(vec![2, 1], x)]);
        let (d, root) = Description::from_sparse(vec![], [(vec![], x), (vec![], x)])?;
        assert_eq!(d.evaluate(root, &[])?, E::ZERO);
        assert!(d.sparse_entries(root)?.is_empty());
        Ok(())
    }

    #[test]
    fn inadmissible_shapes_references_and_serialized_cycles_reject() -> Result<()> {
        let mut d = Description::new(1);
        let one = d.scalar(E::ONE);
        let wide = d.tensor(vec![2], vec![Patch::new(one, vec![3])])?;
        let before = d.node_count();
        assert!(d.tensor(vec![1], vec![Patch::new(wide, vec![0])]).is_err());
        assert!(d.tensor(vec![1], vec![Patch::new(one, vec![2])]).is_err());
        assert!(d.tensor(vec![1], vec![Patch::new(one, vec![])]).is_err());
        assert!(
            d.tensor(vec![1], vec![Patch::new(NodeId(999), vec![0])])
                .is_err()
        );
        assert!(d.tensor(vec![usize::BITS as usize], vec![]).is_err());
        assert_eq!(d.node_count(), before);
        assert!(d.evaluate(wide, &[&[E::ONE]]).is_err());
        assert!(d.coefficient(wide, &[4]).is_err());
        assert!(d.append_sparse(vec![1], [(vec![2], E::ONE)]).is_err());
        let mut encoded = serde_json::to_value(&d)?;
        encoded["nodes"][1]["contents"]["Sum"][0]["tensor"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Description>(encoded).is_err());
        Ok(())
    }
    #[cfg(feature = "prover")]
    #[test]
    fn native_level_plan_matches_closure_values_and_reloaded_graph() -> Result<()> {
        let mut graph = Description::new(2);
        let one = graph.scalar(E::ONE);
        let constants: Vec<_> = (0..130).map(|i| graph.scalar(E::new(3 + i, 17 + 3 * i))).collect();
        let alias = graph.tensor(vec![1, 0], vec![Patch::new(one, vec![0, 0]), Patch::new(one, vec![1, 0])])?;
        let split = graph.tensor(vec![1, 0], vec![Patch::new(constants[0], vec![0, 0]), Patch::new(constants[1], vec![1, 0])])?;
        let mut edges: Vec<_> = constants.iter().enumerate().map(|(i, &id)|
            Patch::scaled(id, vec![i % 8, (i / 8) % 4], E::new(i as u64 + 3, 5))).collect();
        edges.extend([Patch::new(alias, vec![1, 0]), Patch::new(split, vec![0, 1])]);
        let sum = graph.tensor(vec![3, 2], edges)?;
        let empty = graph.tensor(vec![3, 2], Vec::new())?;
        let roots = [sum, split, alias, sum, empty];
        let plan = graph.native_level_plan(&roots)?;
        let mut reachable = std::collections::BTreeSet::new();
        let mut stack = roots.to_vec();
        while let Some(id) = stack.pop() {
            if reachable.insert(id.index()) {
                if let Contents::Sum(edges) = &graph.node(id)?.contents { stack.extend(edges.iter().map(|edge| edge.tensor)); }
            }
        }
        assert_eq!(plan.ids.iter().copied().collect::<std::collections::BTreeSet<_>>(), reachable);
        let mut levels = vec![None; graph.node_count()];
        for (level, offsets) in plan.offsets.windows(2).enumerate() {
            let ids = &plan.ids[offsets[0]..offsets[1]];
            assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
            for &id in ids {
                let children: Vec<_> = match &graph.native[id] {
                    NativeNode::Constant(_) => vec![], NativeNode::Alias(child) => vec![*child],
                    NativeNode::Split { zero, one, .. } => vec![*zero, *one],
                    NativeNode::Sum(edges) => edges.iter().map(|edge| edge.child).collect(),
                };
                assert!(children.iter().all(|&child| levels[child].is_some_and(|value| value < level)));
                assert_eq!(level, children.iter().map(|&child| levels[child].unwrap() + 1).max().unwrap_or(0));
                levels[id] = Some(level);
            }
        }
        assert!(plan.statistics()[3] >= 130); // exercise the parallel-dispatch branch
        let encoded = serde_json::to_vec(&graph)?;
        let reloaded: Description = serde_json::from_slice(&encoded)?;
        let reloaded_plan = reloaded.native_level_plan(&roots)?;
        for seed in 0..3u64 {
            let x: Vec<_> = (0..3).map(|i| E::new(13 + seed + i, 19 + i * 7)).collect();
            let y: Vec<_> = (0..2).map(|i| E::new(23 + seed + i, 29 + i * 11)).collect();
            let point = [&x[..], &y[..]];
            let expected = graph.evaluate_roots(&roots, &point)?;
            assert_eq!(graph.evaluate_prover_roots(&roots, &point)?, expected);
            for parallel in [false, true] {
                assert_eq!(graph.evaluate_prover_levels(&plan, &point, parallel)?, expected);
                assert_eq!(reloaded.evaluate_prover_levels(&reloaded_plan, &point, parallel)?, expected);
            }
        }
        let point = [&[E::ZERO, E::ONE, E::ZERO][..], &[E::ONE, E::ZERO][..]];
        assert_eq!(graph.evaluate_prover_levels(&plan, &point, true)?, graph.evaluate_roots(&roots, &point)?);
        assert_eq!(serde_json::to_vec(&graph)?, encoded);
        assert!(graph.evaluate_prover_levels(&plan, &[], true).is_err());
        assert!(graph.evaluate_prover_levels(&plan, &[&[], &[]], true).is_err());
        assert!(graph.native_level_plan(&[NodeId(graph.node_count())]).is_err());
        let empty_plan = graph.native_level_plan(&[])?;
        assert!(graph.evaluate_prover_levels(&empty_plan, &[], true).is_err());
        assert!(graph.evaluate_prover_levels(&empty_plan, &[&[], &[]], true)?.is_empty());
        Ok(())
    }

}
