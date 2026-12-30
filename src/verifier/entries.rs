//! Materialize validated graph support for the prover. The graph remains the key.
use super::{Entry, Program, shape::CHANNELS};
use crate::{
    E,
    recursive_tensor::{Contents, Description, NodeId},
};
use std::collections::BTreeMap;
use std::ops::Range;

type Coordinate = [usize; 5];
type Support = Vec<(Coordinate, E)>;

/// One immutable normalized support and the component intervals derived from it.
/// Neither field is serialized or accepted independently of the validated graph.
pub(super) struct ProverSupport {
    entries: Vec<Entry>,
    components: Vec<Range<usize>>,
}

impl ProverSupport {
    pub(super) fn new(entries: Vec<Entry>, component_count: usize) -> Self {
        let _index_span = tracing::info_span!("Sparse component range indexing").entered();
        let mut position = 0;
        let components = (0..component_count)
            .map(|component| {
                let start = position;
                while entries
                    .get(position)
                    .is_some_and(|entry| entry.component as usize == component)
                {
                    position += 1;
                }
                start..position
            })
            .collect();
        assert_eq!(position, entries.len(), "validated support component order");
        Self { entries, components }
    }

    pub(super) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(super) fn component(&self, component: usize) -> &[Entry] {
        &self.entries[self.components[component].clone()]
    }
}

#[cfg(test)]
pub(super) fn assert_component_ranges(key: &super::Verifier) {
    let support = key.prover_support();
    let mut original: Vec<&[Entry]> = vec![&[]; key.program.components.len()];
    for run in support.entries().chunk_by(|a, b| a.component == b.component) {
        original[run[0].component as usize] = run;
    }
    for (component, expected) in original.into_iter().enumerate() {
        let actual = support.component(component);
        assert_eq!(actual.len(), expected.len());
        assert!(actual.iter().zip(expected).all(|(a, b)| {
            coordinate(a) == coordinate(b) && a.coefficient == b.coefficient
        }));
        if !actual.is_empty() {
            assert_eq!(actual.as_ptr(), expected.as_ptr(), "same original slice");
        }
    }
}

fn coordinate(entry: &Entry) -> (u32, usize, u32, Option<u32>) {
    (entry.component, entry.channel as usize, entry.row, entry.column)
}

/// Retain the support of the same sparse input that just compiled the graph.
/// Sort and combine in place; no caller can inject this cache into a graph key.
pub(super) fn from_sparse(mut entries: Vec<Entry>, keccak: Option<usize>) -> Vec<Entry> {
    if let Some(component) = keccak {
        entries.extend(super::keccak::fixed_entries(component));
    }
    entries.sort_unstable_by_key(coordinate);
    let mut written = 0;
    for read in 0..entries.len() {
        let entry = entries[read];
        if written != 0 && coordinate(&entries[written - 1]) == coordinate(&entry) {
            // E has characteristic two in this public tower basis.
            entries[written - 1].coefficient[0] ^= entry.coefficient[0];
            entries[written - 1].coefficient[1] ^= entry.coefficient[1];
        } else {
            entries[written] = entry;
            written += 1;
        }
    }
    entries.truncate(written);
    entries.retain(|entry| entry.coefficient != [0, 0]);
    entries
}

struct Edge {
    child: NodeId,
    offset: Coordinate,
    coefficient: E,
}

fn edges(dag: &Description, node: NodeId) -> Vec<Edge> {
    let Contents::Sum(patches) = &dag
        .definition(node)
        .expect("validated tensor node")
        .contents
    else {
        return Vec::new();
    };
    // Coalesce identical occurrences before traversing children. A canceled
    // occurrence can otherwise hide an arbitrarily large dense child.
    let mut combined = BTreeMap::new();
    for patch in patches {
        let offset: Coordinate = patch
            .offsets
            .as_slice()
            .try_into()
            .expect("program tensor rank");
        let entry = combined
            .entry((patch.tensor.index(), offset))
            .or_insert((patch.tensor, E::ZERO));
        entry.1 += E::new(patch.coefficient[0], patch.coefficient[1]);
    }
    combined
        .into_iter()
        .filter_map(|((_, offset), (child, coefficient))| {
            (coefficient != E::ZERO).then_some(Edge {
                child,
                offset,
                coefficient,
            })
        })
        .collect()
}

pub(super) fn expand(program: &Program) -> Vec<Entry> {
    let (dag, root) = program.matrices.description();
    let mut graph: Vec<Option<Vec<Edge>>> = (0..=root.index()).map(|_| None).collect();
    let mut nodes = vec![None; graph.len()];
    let mut uses = vec![0usize; graph.len()];
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let id = node.index();
        if nodes[id].is_some() {
            continue;
        }
        nodes[id] = Some(node);
        let children = edges(dag, node);
        for edge in &children {
            uses[edge.child.index()] += 1;
            pending.push(edge.child);
        }
        graph[id] = Some(children);
    }

    let mut support: Vec<Option<Support>> = (0..graph.len()).map(|_| None).collect();
    for id in 0..graph.len() {
        let Some(node) = nodes[id] else { continue };
        let definition = dag.definition(node).expect("validated tensor node");
        let mut out = Vec::new();
        match &definition.contents {
            Contents::Scalar([lo, hi]) => {
                let value = E::new(*lo, *hi);
                if value != E::ZERO {
                    out.push(([0; 5], value));
                }
            }
            Contents::Sum(_) => {
                for edge in graph[id].as_ref().expect("reachable tensor edges") {
                    let child = edge.child.index();
                    let widths = dag
                        .axis_bits(edge.child)
                        .expect("validated child dimensions");
                    let start: Coordinate =
                        std::array::from_fn(|axis| edge.offset[axis] << widths[axis]);
                    for &(coordinate, value) in
                        support[child].as_ref().expect("earlier tensor support")
                    {
                        let coordinate = std::array::from_fn(|axis| start[axis] + coordinate[axis]);
                        let value = if edge.coefficient == E::ONE {
                            value
                        } else {
                            value * edge.coefficient
                        };
                        out.push((coordinate, value));
                    }
                    uses[child] -= 1;
                    if uses[child] == 0 {
                        support[child] = None;
                    }
                }
                out.sort_unstable_by_key(|(coordinate, _)| *coordinate);
                let mut written = 0;
                for read in 0..out.len() {
                    if written != 0 && out[written - 1].0 == out[read].0 {
                        let value = out[read].1;
                        out[written - 1].1 += value;
                    } else {
                        out[written] = out[read];
                        written += 1;
                    }
                }
                out.truncate(written);
                out.retain(|(_, value)| *value != E::ZERO);
            }
        }
        support[id] = Some(out);
    }
    let mut entries: Vec<_> = support[root.index()]
        .take()
        .expect("root tensor support")
        .into_iter()
        .map(|(coordinate, value)| {
            let [channel, low_row, high_row, source, component] = coordinate;
            assert!(
                source == 1 || source.is_multiple_of(2),
                "validated source coordinates"
            );
            Entry {
                channel: CHANNELS[channel],
                row: (low_row + (high_row << program.words()))
                    .try_into()
                    .expect("validated matrix row"),
                column: (source != 1)
                    .then(|| (source / 2).try_into().expect("validated matrix column")),
                component: component.try_into().expect("validated matrix component"),
                coefficient: [value.c0, value.c1],
            }
        })
        .collect();
    entries.sort_unstable_by_key(coordinate);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        recursive_tensor::Patch,
        verifier::{Component, Matrices, Profile, ProgramShape, View},
    };

    #[test]
    fn sparse_constructor_preserves_graph_identity_and_exact_support() {
        use crate::dsl::{Builder, Program as DslProgram, Subcircuit};
        use crate::verifier::{BooleanBackend, SparseProgram, Verifier};
        let mut builder = Builder::new(2);
        let product = builder.mul64(builder.input(0), builder.input(1));
        let bit = builder.and_bits(builder.input(0).bit(3), builder.input(1).bit(5));
        let packed = builder.pack_bits(&[bit]);
        let boxed = builder.subcircuit(&Subcircuit::mul64(), &[product, packed])[0];
        let mut natives = vec![crate::programs::evm::hash::permutation()];
        #[cfg(feature = "bitz")]
        natives.push(crate::programs::mul256::definition());
        let mixed = DslProgram::compile_with_natives(
            0, vec![builder.finish(&[product, packed, boxed])], natives,
        ).unwrap().source;
        let keccak_zero = DslProgram::compile_with_natives(
            0, vec![], vec![crate::programs::evm::hash::permutation()],
        ).unwrap().source;
        let empty = ProverSupport::new(Vec::new(), 4);
        assert!((0..4).all(|component| empty.component(component).is_empty()));
        let gaps = ProverSupport::new(
            [1, 3].map(|component| Entry {
                component,
                channel: CHANNELS[0],
                row: 0,
                column: None,
                coefficient: [1, 0],
            }).to_vec(),
            5,
        );
        for component in 0..5 {
            assert_eq!(gaps.component(component).len(), usize::from(component % 2 == 1));
        }
        let support = |entries: &[Entry]| entries.iter()
            .map(|entry| (coordinate(entry), entry.coefficient)).collect::<Vec<_>>();
        for source in [mixed, keccak_zero] {
            for boolean in [BooleanBackend::Ordinary, BooleanBackend::Rmfe16] {
                for bits in [false, true] {
                    let profile = Profile { boolean, ..Default::default() };
                    let mut sparse = if bits {
                        SparseProgram::from_rcs_bits(&source, profile)
                    } else {
                        SparseProgram::from_rcs(&source, profile)
                    }.unwrap();
                    if let Some(entry) = sparse.tensor.first().copied() {
                        // Preserve the nontrivial original ordering, duplicates
                        // and zero entries while compiling the graph.
                        sparse.tensor.extend([entry, entry]);
                        sparse.tensor.push(Entry { coefficient: [0, 0], ..entry });
                        sparse.tensor.reverse();
                    }
                    let fallback = Verifier::new(sparse.clone().compile().unwrap());
                    let cached = Verifier::from_sparse(sparse).unwrap();
                    assert_eq!(fallback.program_id(), cached.program_id());
                    let encoded = serde_json::to_vec(fallback.program()).unwrap();
                    assert_eq!(encoded, serde_json::to_vec(cached.program()).unwrap());
                    assert!(fallback.entries.get().is_none());
                    assert!(cached.entries.get().is_some());
                    assert_eq!(support(fallback.entry_slice()), support(cached.entry_slice()));
                    let loaded = Verifier::new(serde_json::from_slice(&encoded).unwrap());
                    assert!(loaded.entries.get().is_none());
                    assert_eq!(support(loaded.entry_slice()), support(cached.entry_slice()));
                    for key in [&fallback, &cached, &loaded] {
                        assert_component_ranges(key);
                    }
                }
            }
        }
    }

    #[test]
    fn sparse_constructor_validates_before_dropping_zero_entries() {
        use crate::verifier::{SparseProgram, Verifier};
        let source = crate::dsl::Program::compile_with_natives(
            0, vec![], vec![crate::programs::evm::hash::permutation()],
        ).unwrap().source;
        let mut sparse = SparseProgram::from_rcs(&source, Profile::default()).unwrap();
        sparse.tensor.push(Entry {
            channel: super::super::Channel::Right, row: 0, column: None,
            component: 0, coefficient: [0, 0],
        });
        // Keccak support is fixed. Even an otherwise removable user zero
        // entry is invalid and must fail before any cache normalization.
        assert!(Verifier::from_sparse(sparse).is_err());
    }

    #[test]
    fn canceled_dense_children_do_not_expand_and_wide_indices_survive() {
        let shape = ProgramShape {
            profile: Profile {
                x_max: 32,
                ..Default::default()
            },
            entry: 0,
            input_bits: 32,
            output_bits: 32,
            tuple_words: 2,
            components: vec![Component {
                view: View::Word,
                boolean_words: None,
                keccak: false,
            mul256: false,
                slots: [0, 0],
            }],
        };
        let mut dag = Description::new(5);
        let one = dag.scalar(E::ONE);
        let mut dimensions = vec![0, 0, 0, 1, 0];
        let mut dense = dag
            .tensor(dimensions.clone(), vec![Patch::new(one, vec![0; 5])])
            .unwrap();
        for _ in 0..32 {
            dimensions[3] += 1;
            dense = dag
                .tensor(
                    dimensions.clone(),
                    vec![
                        Patch::new(dense, vec![0; 5]),
                        Patch::new(dense, vec![0, 0, 0, 1, 0]),
                    ],
                )
                .unwrap();
        }
        // This child has 2^32 nonzero source columns. Its two equal occurrences cancel.
        let value = dag.scalar(E::new(7, 13));
        let local = dag
            .tensor(
                vec![0, 1, 31, 33, 0],
                vec![
                    Patch::new(dense, vec![0; 5]),
                    Patch::new(dense, vec![0; 5]),
                    Patch::new(
                        value,
                        vec![0, 1, (1usize << 31) - 1, 2 * u32::MAX as usize, 0],
                    ),
                ],
            )
            .unwrap();
        let root = dag
            .tensor(vec![3, 1, 31, 33, 0], vec![Patch::new(local, vec![0; 5])])
            .unwrap();
        let matrices = Matrices::from_description(&shape, dag, root).unwrap();
        let entries = expand(&Program { shape, matrices });
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].channel as usize, 0);
        assert_eq!(entries[0].row, u32::MAX);
        assert_eq!(entries[0].column, Some(u32::MAX));
        assert_eq!(entries[0].coefficient, [7, 13]);
    }

    #[cfg(feature = "prover")]
    #[test]
    #[ignore = "full aggregation key materialization and memory audit"]
    fn aggregate_graph_materialization_matches_the_compiler() {
        use crate::verifier::{BooleanBackend, SparseProgram, Verifier};
        let source = crate::programs::aggregate::program().unwrap();
        let sparse = SparseProgram::from_rcs(
            &source,
            Profile {
                boolean: BooleanBackend::Rmfe16,
                ..Default::default()
            },
        )
        .unwrap();
        let mut expected = BTreeMap::<_, E>::new();
        for entry in sparse.tensor.iter().copied().chain(
            sparse
                .components
                .iter()
                .position(|c| c.keccak)
                .into_iter()
                .flat_map(super::super::keccak::fixed_entries),
        ) {
            *expected
                .entry((
                    entry.component,
                    entry.channel as usize,
                    entry.row,
                    entry.column,
                ))
                .or_default() += entry.value();
        }
        expected.retain(|_, value| *value != E::ZERO);
        let key = Verifier::new(sparse.compile().unwrap());
        let start = std::time::Instant::now();
        let entries = key.entry_slice();
        let elapsed = start.elapsed();
        assert_eq!(entries.len(), expected.len());
        for (entry, (index, value)) in entries.iter().zip(expected) {
            assert_eq!(
                (
                    entry.component,
                    entry.channel as usize,
                    entry.row,
                    entry.column
                ),
                index
            );
            assert_eq!(entry.value(), value);
        }
        let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        println!(
            "aggregate graph entries={} expansion_ms={:.3} entry_bytes={} {}",
            entries.len(),
            elapsed.as_secs_f64() * 1000.0,
            std::mem::size_of_val(entries),
            rss.lines()
                .find(|line| line.starts_with("VmHWM:"))
                .unwrap_or("peak RSS unavailable")
        );
    }
}
