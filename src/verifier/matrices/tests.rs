use super::*;
use crate::transcript::{dot, eq_kernel};
use crate::verifier::{
    BooleanBackend, Component, Profile, SparseProgram, Verifier, View, shape::CHANNELS,
    tensor::Operands, tiling::Suffix,
};

enum Weights {
    Full(Vec<E>),
    Chunked(Suffix),
}
impl Weights {
    fn new(point: &[E], chunk: usize) -> Self {
        if point.len() <= 16 {
            Self::Full(eq_kernel(point))
        } else {
            Self::Chunked(Suffix::new(point, chunk))
        }
    }
    fn at(&self, i: usize) -> E {
        match self {
            Self::Full(t) => t[i],
            Self::Chunked(t) => t.fixed(i as u64, 0),
        }
    }
}

// Sparse entry scan used before introducing patch descriptions. Small axes use
// full equality tables, wide axes use chunked tables, and component weights are
// factored out of the inner loop. Also serves as the benchmark reference.
fn sparse(
    key: &Verifier,
    entries: &[Entry],
    row: impl Fn(usize, usize) -> E,
    source: &[E],
    channel: &[E],
    component: impl Fn(usize) -> E,
) -> E {
    let source = Weights::new(source, key.program.profile.chunk_bits as usize);
    let mut sums = vec![[E::ZERO; 8]; key.program.components.len()];
    for e in entries {
        let op = e.channel as usize;
        let v = row(op, e.row as usize) * source.at(e.column.map_or(1, |x| 2 * x as usize));
        sums[e.component as usize][op] += if e.value() == E::ONE {
            v
        } else {
            v * e.value()
        };
    }
    sums.iter()
        .enumerate()
        .map(|(i, s)| component(i) * dot(channel, s))
        .sum()
}

fn sparse_fresh(key: &Verifier, entries: &[Entry], q: &TemplateClaim) -> E {
    let [native, boolean, slot] = [&q.operands.native, &q.operands.boolean, &q.operands.slot]
        .map(|p| Weights::new(p, key.program.profile.chunk_bits as usize));
    let w = key.program.words();
    sparse(
        key,
        entries,
        |op, r| match op {
            0..=2 => native.at(r),
            3..=5 => boolean.at(r),
            _ => q.operands.gamma[r & ((1 << w) - 1)] * slot.at(r >> w),
        },
        &q.u,
        &q.operands.scales,
        |i| eq_index(&q.z0, i) * eq_index(&q.z, i),
    )
}

fn sparse_point(key: &Verifier, entries: &[Entry], p: &[E]) -> E {
    let (op, p) = p.split_at(3);
    let (row, p) = p.split_at(key.program.output_bits as usize);
    let (source, component) = p.split_at(1 + key.program.input_bits as usize);
    let row = Weights::new(row, key.program.profile.chunk_bits as usize);
    sparse(
        key,
        entries,
        |_, r| row.at(r),
        source,
        &eq_kernel(op),
        |i| eq_index(component, i),
    )
}

fn points(key: &Verifier) -> (Vec<E>, TemplateClaim) {
    let p = &key.program;
    let mut seed = 101u64;
    let mut take = |n: usize| {
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                E::new(seed, seed.rotate_left(19))
            })
            .collect::<Vec<_>>()
    };
    (
        take(p.tensor_dimension()),
        TemplateClaim {
            identity: key.id,
            u: take(1 + p.input_bits as usize),
            z0: take(p.z()),
            z: take(p.z()),
            value: E::ZERO,
            operands: Operands {
                native: take(p.output_bits as usize),
                boolean: take(p.output_bits as usize),
                slot: take(p.slots() + 1),
                gamma: take(p.tuple_words as usize),
                scales: take(8).try_into().unwrap(),
            },
        },
    )
}

// The pre-change portable-E contraction, retained only as an arithmetic oracle.
#[cfg(feature = "prover")]
fn portable_source_contractions(key: &Verifier, q: &TemplateClaim, selected: &[bool]) -> Vec<E> {
    let matrix = &key.program.matrices;
    let groups = matrix.prepared_groups().unwrap();
    let words = key.program.words();
    let (native_low, native_high) = q.operands.native.split_at(words);
    let (bit_low, bit_high) = q.operands.boolean.split_at(words);
    let (slots, tail) = q.operands.slot.split_at(key.program.slots());
    let slot_scale = eq_index(tail, 0);
    let mut sums = vec![E::ZERO; selected.len()];
    for (group, (low, high)) in [(native_low, native_high), (bit_low, bit_high), (&[][..], slots)].into_iter().enumerate() {
        let matrices: Vec<_> = groups[group].iter().filter(|m| selected[m.component]).collect();
        let roots: Vec<_> = matrices.iter().map(|m| m.root).collect();
        let values = matrix.dag.evaluate_roots(&roots, &[&[], low, high, &q.u, &[]]).unwrap();
        for (matrix, value) in matrices.into_iter().zip(values) {
            let term = value * q.operands.scales[matrix.channel];
            sums[matrix.component] += if group == 2 { term * q.operands.gamma[matrix.word] * slot_scale } else { term };
        }
    }
    sums
}

#[cfg(feature = "prover")]
fn sparse_source_contractions(key: &Verifier, q: &TemplateClaim, selected: &[bool]) -> Vec<E> {
    let source = eq_kernel(&q.u);
    let [native, boolean, slots] = [&q.operands.native, &q.operands.boolean, &q.operands.slot].map(|p| eq_kernel(p));
    let mask = (1 << key.program.words()) - 1;
    let mut sums = vec![E::ZERO; selected.len()];
    for entry in key.entry_slice() {
        if !selected[entry.component as usize] { continue; }
        let channel = entry.channel as usize;
        let row = entry.row as usize;
        let weight = match channel {
            0..=2 => native[row],
            3..=5 => boolean[row],
            _ => q.operands.gamma[row & mask] * slots[row >> key.program.words()],
        };
        let mut term = weight * source[entry.column.map_or(1, |x| 2 * x as usize)];
        if entry.value() != E::ONE { term *= entry.value(); }
        sums[entry.component as usize] += term * q.operands.scales[channel];
    }
    sums
}

#[cfg(feature = "prover")]
#[test]
fn fast_prover_contractions_match_portable_and_sparse_views() {
    use crate::dsl::{Builder, Program as DslProgram, Subcircuit};
    let mut builder = Builder::new(2);
    let product = builder.mul64(builder.input(0), builder.input(1));
    let bit = builder.and_bits(builder.input(0).bit(3), builder.input(1).bit(5));
    let packed = builder.pack_bits(&[bit]);
    let boxed = builder.subcircuit(&Subcircuit::mul64(), &[product, packed])[0];
    let source = DslProgram::compile_with_natives(0, vec![builder.finish(&[product, packed, boxed])],
        vec![crate::programs::evm::hash::permutation()]).unwrap().source;
    for boolean in [BooleanBackend::Ordinary, BooleanBackend::Rmfe16] {
        for bits in [false, true] {
            let profile = Profile { boolean, ..Default::default() };
            let sparse = if bits { SparseProgram::from_rcs_bits(&source, profile) }
                else { SparseProgram::from_rcs(&source, profile) }.unwrap();
            let mut key = Verifier::from_sparse(sparse).unwrap();
            let (_, q) = points(&key);
            let encoded = serde_json::to_vec(key.program()).unwrap();
            let id = key.program_id();
            let n = key.program.components.len();
            let selections = [vec![true; n], vec![false; n],
                (0..n).map(|i| i == 0).collect(), (0..n).map(|i| i % 2 == 0).collect(),
                (0..n).map(|i| i != 0).collect(), vec![true; n]];
            for selected in selections {
                let expected = portable_source_contractions(&key, &q, &selected);
                assert_eq!(expected, sparse_source_contractions(&key, &q, &selected));
                for mode in [super::ExperimentalBooleanMatrixEvaluation::SelectedRoots,
                    super::ExperimentalBooleanMatrixEvaluation::SerialLevels,
                    super::ExperimentalBooleanMatrixEvaluation::ParallelLevels] {
                    key.set_experimental_boolean_matrix_evaluation(mode).unwrap();
                    let actual = key.program.matrices.source_contractions(&key.program, &q.operands, &q.u, &selected).unwrap();
                    assert_eq!(actual, expected);
                    assert_eq!(key.program_id(), id);
                    assert_eq!(serde_json::to_vec(key.program()).unwrap(), encoded);
                    assert!(key.program.matrices.source_contractions(&key.program, &q.operands, &q.u, &selected[..n - 1]).is_err());
                }
            }
            let cloned = Verifier::new(key.program().clone());
            assert!(cloned.experimental_boolean_matrix_plan_statistics().is_some());
            assert_eq!(cloned.program_id(), id);
            let selected = vec![true; n];
            assert_eq!(cloned.program.matrices.source_contractions(&cloned.program, &q.operands, &q.u, &selected).unwrap(),
                portable_source_contractions(&key, &q, &selected));
            for mode in [super::ExperimentalBooleanMatrixEvaluation::SelectedRoots,
                super::ExperimentalBooleanMatrixEvaluation::SerialLevels,
                super::ExperimentalBooleanMatrixEvaluation::ParallelLevels] {
                key.set_experimental_boolean_matrix_evaluation(mode).unwrap();
                assert_eq!(key.program.matrices.source_contractions(&key.program, &q.operands, &[], &vec![false; n]).unwrap(), vec![E::ZERO; n]);
                assert!(key.program.matrices.source_contractions(&key.program, &q.operands, &[], &selected).is_err());
            }
            let program = serde_json::from_slice(&encoded).unwrap();
            let mut reloaded = Verifier::new(program);
            assert!(reloaded.experimental_boolean_matrix_plan_statistics().is_none());
            for mode in [super::ExperimentalBooleanMatrixEvaluation::SerialLevels,
                super::ExperimentalBooleanMatrixEvaluation::ParallelLevels] {
                reloaded.set_experimental_boolean_matrix_evaluation(mode).unwrap();
                let selected = vec![true; n];
                assert_eq!(reloaded.program.matrices.source_contractions(&reloaded.program, &q.operands, &q.u, &selected).unwrap(),
                    portable_source_contractions(&key, &q, &selected));
            }
        }
    }
}

#[cfg(feature = "prover")]
#[test]
#[ignore = "explicit full EVM key off-cube validation; requires RCS_MATRIX_SOURCE and RCS_MATRIX_STATEMENT"]
fn fast_prover_full_key_contractions_match_portable_and_sparse() {
    use std::time::Instant;
    let source = std::fs::read_to_string(std::env::var("RCS_MATRIX_SOURCE").unwrap()).unwrap();
    let (model, _) = crate::programs::evm::circuit::compile(&source, 0).unwrap();
    drop(source);
    let bridge = crate::programs::evm::message_proof::MessageProofBridge::new(model.source).unwrap();
    let statement: crate::Statement = serde_json::from_slice(&std::fs::read(std::env::var("RCS_MATRIX_STATEMENT").unwrap()).unwrap()).unwrap();
    let key = Verifier::from_rcs(bridge.source(), Profile::default()).unwrap();
    assert_eq!(format!("{:?}", key.program_id()), "Digest([96, 77, 16, 142, 255, 142, 118, 250, 249, 238, 186, 41, 232, 167, 169, 254, 21, 107, 152, 11, 197, 7, 27, 199, 150, 152, 66, 143, 131, 212, 25, 4])");
    super::super::entries::assert_component_ranges(&key);
    let (_, mut q) = points(&key);
    let mut reports = Vec::new();
    for probe in 0..2 {
        if probe != 0 {
            for point in [&mut q.u, &mut q.operands.native, &mut q.operands.boolean, &mut q.operands.slot, &mut q.operands.gamma] {
                for value in point { *value = E::new(value.c0.rotate_left(7) ^ 91, value.c1.rotate_right(11) ^ 37); }
            }
        }
        let selected: Vec<_> = statement.counts.iter().map(|&count| count == 0 || probe == 1).collect();
        let start = Instant::now();
        let actual = key.program.matrices.source_contractions(&key.program, &q.operands, &q.u, &selected).unwrap();
        let fast_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        assert_eq!(actual, portable_source_contractions(&key, &q, &selected));
        let portable_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        assert_eq!(actual, sparse_source_contractions(&key, &q, &selected));
        let sparse_ms = start.elapsed().as_secs_f64() * 1000.;
        reports.push(serde_json::json!({"probe":probe,"selected_components":selected.iter().filter(|&&v| v).count(),"fast_ms":fast_ms,"portable_ms":portable_ms,"sparse_ms":sparse_ms,"portable_equal":true,"sparse_equal":true}));
    }
    let report = serde_json::json!({"program_id":format!("{:?}",key.program_id()),"components":key.program.components.len(),"nodes":key.tensor_description().0.node_count(),"patches":key.tensor_description().0.patch_count(),"probes":reports});
    eprintln!("{report}");
    if let Ok(path) = std::env::var("RCS_FAST_SCALAR_REPORT") { std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap(); }
}

#[test]
fn both_decisions_agree_with_sparse_entries_off_cube() {
    let mut tensor = vec![];
    for (c, k) in CHANNELS.into_iter().enumerate() {
        for i in 0..5 {
            tensor.push(Entry {
                channel: k,
                component: (c % 3) as u32,
                row: if c >= 6 { 4 * (i % 3) + i % 3 } else { i * 3 },
                column: (i != 0).then_some(i),
                coefficient: if (3..6).contains(&c) {
                    [1, 0]
                } else {
                    [13 + i as u64, 2]
                },
            });
        }
    }
    tensor.extend([tensor[1], tensor[1]]);
    let key = Verifier::new(
        SparseProgram {
            profile: Profile::default(),
            entry: 0,
            input_bits: 4,
            output_bits: 4,
            tuple_words: 3,
            components: vec![
                Component {
                    view: View::Bit,
                    boolean_words: None,
                    slots: [3, 3],
                    keccak: false,
                    mul256: false,
                };
                3
            ],
            subcircuits: vec![],
            tensor: tensor.clone(),
        }
        .compile()
        .unwrap(),
    );
    let (point, mut fresh) = points(&key);
    fresh.value = sparse_fresh(&key, &tensor, &fresh);
    assert!(key.decide_fresh(&fresh));
    assert_eq!(key.program.matrices.fresh_scalar(&key.program, &fresh).unwrap(), fresh.value);
    #[cfg(feature = "prover")]
    for component in 0..key.program.components.len() {
        let selected: Vec<_> = (0..key.program.components.len()).map(|i| i == component).collect();
        let values = key.program.matrices.source_contractions(
            &key.program, &fresh.operands, &fresh.u, &selected,
        ).unwrap();
        fresh.z0 = (0..key.program.z()).map(|bit| E::new(((component >> bit) & 1) as u64, 0)).collect();
        fresh.z = fresh.z0.clone();
        assert_eq!(values[component], sparse_fresh(&key, &tensor, &fresh));
        assert!(values.iter().enumerate().all(|(i, &value)| selected[i] || value == E::ZERO));
    }
    assert!(key.decide_accumulator(&crate::verifier::Accumulator {
        program_id: key.program_id(),
        value: sparse_point(&key, &tensor, &point),
        point,
    }));
    #[cfg(feature = "prover")]
    assert!(
        key.entries.get().is_none(),
        "verification expanded the prover's sparse rows"
    );
}

#[test]
fn affine_constants_leave_identical_local_maps_at_word_zero_and_four() {
    use crate::recursive_tensor::Contents;
    let mut dag = Description::new(5);
    let component = Component {
        view: View::Word,
        boolean_words: None,
        keccak: false,
            mul256: false,
        slots: [0, 0],
    };
    let blocks = [0, 4].map(|first_word| SubcircuitBlock {
        first_word,
        log_words: 0,
        bit_rows: None,
        field_rows: None,
    });
    let root = gate_matrix(
        &mut dag,
        [0, 1, 0, 4, 0],
        &component,
        blocks.iter().enumerate().map(|(i, b)| (b, (i as u32, 0))),
        vec![
            (0, 0, E::ONE),
            (1, 8, E::ONE),
            (0, 1, E::new(5, 2)),
            (1, 1, E::new(7, 9)),
        ],
    )
    .unwrap();
    let Contents::Sum(patches) = &dag.definition(root).unwrap().contents else {
        panic!()
    };
    assert_eq!(patches.len(), 3);
    assert_eq!(patches[1].tensor, patches[2].tensor);
    assert_eq!(
        dag.coefficient(root, &[0, 0, 0, 1, 0]).unwrap(),
        E::new(5, 2)
    );
    assert_eq!(
        dag.coefficient(root, &[0, 1, 0, 1, 0]).unwrap(),
        E::new(7, 9)
    );
}

#[test]
#[ignore = "optimized native verifier comparison on the two application keys"]
fn compare_application_matrices() {
    use std::{
        hint::black_box,
        time::{Duration, Instant},
    };
    fn median(mut f: impl FnMut() -> E) -> Duration {
        black_box(f());
        let mut times = (0..11)
            .map(|_| {
                let t = Instant::now();
                black_box(f());
                t.elapsed()
            })
            .collect::<Vec<_>>();
        times.sort();
        times[times.len() / 2]
    }
    let profile = Profile {
        boolean: BooleanBackend::Rmfe16,
        ..Profile::default()
    };
    for (name, source) in [
        (
            "XMSS",
            crate::programs::xmss_1_layer::program as fn() -> crate::Result<crate::Program>,
        ),
        ("aggregation", crate::programs::aggregate::program),
    ] {
        let input = SparseProgram::from_rcs(&source().unwrap(), profile).unwrap();
        let mut tensor = input.tensor.clone();
        if let Some(id) = input.components.iter().position(|c| c.keccak) {
            tensor.extend(crate::verifier::keccak::fixed_entries(id));
        }
        let start = Instant::now();
        let key = input.compile().unwrap();
        let compile = start.elapsed();
        let encoded = serde_json::to_vec(&key).unwrap();
        drop(key);
        let start = Instant::now();
        let key = Verifier::new(serde_json::from_slice(&encoded).unwrap());
        let load = start.elapsed();
        let (dag, _) = key.tensor_description();
        let (p, q) = points(&key);
        let fresh = || key.program().matrices.fresh(key.program(), &q).unwrap();
        let point = || key.program().matrices.evaluate(key.program(), &p).unwrap();
        assert_eq!(point(), sparse_point(&key, &tensor, &p));
        assert_eq!(fresh(), sparse_fresh(&key, &tensor, &q));
        println!(
            "{name}: {} sparse inputs, {} key bytes, {} nodes, {} patches; compile {compile:?}, load {load:?}; accumulator sparse {:?}, graph {:?}; fresh sparse {:?}, graph {:?}",
            tensor.len(),
            encoded.len(),
            dag.node_count(),
            dag.patch_count(),
            median(|| sparse_point(&key, &tensor, &p)),
            median(point),
            median(|| sparse_fresh(&key, &tensor, &q)),
            median(fresh)
        );
    }
}

#[cfg(feature = "prover")]
#[test]
#[ignore = "explicit current full-key level-plan validation; requires RCS_MATRIX_SOURCE and RCS_MATRIX_STATEMENT"]
fn boolean_levels_full_key_match_original_and_portable_off_cube() {
    use super::ExperimentalBooleanMatrixEvaluation::{SelectedRoots, SerialLevels, ParallelLevels};
    use std::time::Instant;
    let source = std::fs::read_to_string(std::env::var("RCS_MATRIX_SOURCE").unwrap()).unwrap();
    let (model, _) = crate::programs::evm::circuit::compile(&source, 0).unwrap();
    drop(source);
    let bridge = crate::programs::evm::message_proof::MessageProofBridge::new(model.source).unwrap();
    let statement: crate::Statement = serde_json::from_slice(&std::fs::read(std::env::var("RCS_MATRIX_STATEMENT").unwrap()).unwrap()).unwrap();
    let mut key = Verifier::from_rcs(bridge.source(), Profile::default()).unwrap();
    let identity = key.program_id();
    let (_, mut q) = points(&key);
    let start = Instant::now();
    key.set_experimental_boolean_matrix_evaluation(SerialLevels).unwrap();
    let setup_ms = start.elapsed().as_secs_f64() * 1000.;
    let statistics = key.experimental_boolean_matrix_plan_statistics().unwrap();
    let mut probes = Vec::new();
    for probe in 0..2 {
        if probe != 0 {
            for values in [&mut q.u, &mut q.operands.native, &mut q.operands.boolean, &mut q.operands.slot, &mut q.operands.gamma] {
                for value in values { *value = E::new(value.c0.rotate_left(7) ^ 91, value.c1.rotate_right(11) ^ 37); }
            }
        }
        let selected: Vec<_> = statement.counts.iter().map(|&count| count == 0 || probe == 1).collect();
        key.set_experimental_boolean_matrix_evaluation(SelectedRoots).unwrap();
        let expected = key.program.matrices.source_contractions(&key.program, &q.operands, &q.u, &selected).unwrap();
        assert_eq!(expected, portable_source_contractions(&key, &q, &selected));
        assert_eq!(expected, sparse_source_contractions(&key, &q, &selected));
        for mode in [SerialLevels, ParallelLevels] {
            key.set_experimental_boolean_matrix_evaluation(mode).unwrap();
            let start = Instant::now();
            assert_eq!(key.program.matrices.source_contractions(&key.program, &q.operands, &q.u, &selected).unwrap(), expected);
            probes.push(serde_json::json!({"probe":probe,"mode":format!("{mode:?}"),"elapsed_ms":start.elapsed().as_secs_f64()*1000.,"exact":true}));
        }
    }
    assert_eq!(identity, key.program_id());
    let report = serde_json::json!({"program_id":format!("{identity:?}"),"statistics":statistics,"setup_ms":setup_ms,"probes":probes,"scope":"Value oracle only; not a proof timing."});
    eprintln!("{report}");
    if let Ok(path) = std::env::var("RCS_MATRIX_LEVEL_REPORT") { std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap(); }
}
