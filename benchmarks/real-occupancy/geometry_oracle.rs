//! Direct-source geometry oracle against frozen public RCS APIs; no proof run.
//! Private production helpers are included verbatim, not reimplemented.
pub use rcs::{E, Error, ErrorPath, ErrorType, Program, Result, programs};
pub use rcs::description::WordSource;
#[path = "../../src/description/projection.rs"]
pub(crate) mod original_projection;
mod description {
    pub use rcs::description::*;
    pub(crate) use crate::original_projection as projection;
}
#[path = "../../src/programs/evm/validate.rs"]
mod validate;
#[path = "../../src/programs/evm/visit_geometry.rs"]
mod visit_geometry;
use description::{AffineBit, Component, FieldAffine, Layer, Relation};
use rcs::verifier::{BooleanBackend, Channel, Profile, SparseProgram};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
use visit_geometry::{BooleanRetention, PreparedGeometry, Scan};
type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
fn names(p: &Program) -> Vec<String> { (0..p.components.len()).map(|i| format!("component_{i}")).collect() }
fn source(components: Vec<Component>) -> Program { Program { version: rcs::PROTOCOL_VERSION, entry: 0, components } }
fn layer(second: u32) -> Layer {
    Layer {
        left: vec![AffineBit::wire(0), AffineBit::constant(true), AffineBit::default(), AffineBit::wire(second), AffineBit::default(), AffineBit::default()],
        right: vec![AffineBit::wire(1), AffineBit::wire(10), AffineBit::default(), AffineBit::default(), AffineBit::default(), AffineBit::default()],
        add: vec![AffineBit::wire(2), AffineBit::wire(10), AffineBit::default(), AffineBit::default(), AffineBit::default(), AffineBit::default()],
    }
}
fn packet() -> WordSource {
    WordSource::Affine(vec![AffineBit { constant: true, terms: vec![0, 0, 7] }, AffineBit { constant: false, terms: vec![1, 9] }])
}
fn fixtures() -> Vec<Component> {
    vec![
        Component { subcircuits: vec![], witness_words: 2, relation: Relation::R1cs { constraints: layer(64) },
            left: vec![vec![WordSource::Constant(0), WordSource::Constant(7), WordSource::Witness(0), packet()]], right: vec![] },
        Component { subcircuits: vec![], witness_words: 3, relation: Relation::MixedR1cs { boolean_words: 1,
            constraints: layer(63), rows: vec![[FieldAffine { constant: [3, 7], terms: vec![(0, [0, 0]), (64, [2, 0]), (65, [0, 9])] }, FieldAffine::default(), FieldAffine::default()]] },
            left: vec![vec![WordSource::Witness(0), WordSource::Witness(1), packet()]], right: vec![vec![WordSource::Constant(9)]] },
        Component { subcircuits: vec![], witness_words: 2, relation: Relation::FieldR1cs {
            rows: vec![[FieldAffine { constant: [3, 0], terms: vec![(0, [1, 0]), (0, [1, 0]), (1, [0, 4])] }, FieldAffine::default(), FieldAffine::default()]] },
            left: vec![vec![WordSource::Witness(1), WordSource::Constant(0)]], right: vec![vec![WordSource::Constant(3)]] },
    ]
}
fn column(channel: Channel) -> usize {
    match channel { Channel::A => 0, Channel::B => 1, Channel::C => 2, Channel::BitA => 3,
        Channel::BitB => 4, Channel::BitC => 5, Channel::Left => 6, Channel::Right => 7 }
}
fn compare_matrix(source: &Program) -> Outcome<()> {
    let ns = names(source); let prepared = PreparedGeometry::new(source, &ns)?;
    let frames = source.components.iter().map(|c| vec![vec![0; c.witness_words as usize]]).collect::<Frames>();
    let geometry = prepared.collect(&frames, Scan::CountsOnly)?;
    let sparse = SparseProgram::from_rcs(source, Profile { boolean: BooleanBackend::Rs64, ..Default::default() })?;
    let mut actual = vec![[0u64; 8]; source.components.len()];
    for entry in sparse.tensor { actual[entry.component as usize][column(entry.channel)] += 1; }
    for (component, expected) in geometry.components.iter().zip(actual) {
        assert_eq!(component.source_matrix_entries_per_visit, expected);
        assert!(component.boolean_retention.is_none());
    }
    Ok(())
}
fn independent_retention(component: &Component, frames: &[Vec<u64>]) -> BooleanRetention {
    let mut out = BooleanRetention::default();
    let Some(layer) = component.local_r1cs() else { return out };
    // An independent dense Boolean table, including empty trailing rows.
    for row in 0..layer.left.len() {
        let values = frames.iter().map(|frame| [&layer.left[row], &layer.right[row], &layer.add[row]].map(|form| {
            let mut v = form.constant;
            for &bit in &form.terms { v ^= (frame[bit as usize / 64] >> (bit % 64)) & 1 == 1; }
            v
        })).collect::<Vec<_>>();
        let active = values.iter().any(|v| v.iter().any(|&b| b));
        if active { out.retained_rows += 1; }
        for pack in values.chunks(64) {
            let nonzero = pack.iter().filter(|v| v.iter().any(|&b| b)).count();
            out.nonzero_abc_packs += u64::from(nonzero != 0);
            out.nonzero_abc_lanes += nonzero as u64;
            out.violated_boolean_cells += pack.iter().filter(|v| (v[0] && v[1]) != v[2]).count() as u64;
        }
    }
    let n = frames.len() as u64; let packs = n.div_ceil(64);
    out.retained_row_pack_capacity = out.retained_rows * packs;
    out.zero_packs_inside_retained_rows = out.retained_row_pack_capacity - out.nonzero_abc_packs;
    out.retained_live_lane_capacity = out.retained_rows * n;
    out.retained_padding_lanes = out.retained_rows * (64 * packs - n);
    out
}
fn oracle() -> Outcome<()> {
    let p = source(fixtures()); compare_matrix(&p)?;
    let ns = names(&p); let prepared = PreparedGeometry::new(&p, &ns)?;
    let mut cases = 0;
    for count in [0usize, 1, 3, 63, 64, 65, 129] {
        for pattern in 0..4 {
            let frames = p.components.iter().map(|c| (0..count).map(|i| {
                let mut frame = vec![0; c.witness_words as usize];
                match pattern {
                    0 => (),
                    1 if i + 1 == count => { frame[0] = 7; if frame.len() > 1 { frame[1] = 1; } },
                    2 => { frame.fill(u64::MAX); },
                    3 => { for (j, w) in frame.iter_mut().enumerate() { *w = (i as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15) ^ j as u64; } },
                    _ => (),
                }
                frame
            }).collect::<Vec<_>>()).collect::<Frames>();
            let result = prepared.collect(&frames, Scan::BooleanRetention)?;
            for ((c, rows), got) in p.components.iter().zip(&frames).zip(&result.components) {
                assert_eq!(got.boolean_retention.as_ref().unwrap(), &independent_retention(c, rows));
                assert_eq!(got.source_words, u64::from(c.witness_words) * count as u64);
            }
            assert_eq!(result.totals.visits, 3 * count as u64); cases += 1;
        }
    }
    for id in [0usize, 1] {
        let mut components = if id == 1 { vec![fixtures().remove(0)] } else { vec![] };
        let keccak = rcs::programs::keccak::callable_permutation(id);
        components.push(keccak.clone()); let p = source(components); compare_matrix(&p)?;
        let prepared = PreparedGeometry::new(&p, &names(&p))?;
        let frames = p.components.iter().map(|c| vec![vec![0; c.witness_words as usize]]).collect::<Frames>();
        let result = prepared.collect(&frames, Scan::CountsOnly)?;
        let expected = 3200 + u64::from(id != 0);
        assert_eq!(result.components[id].implicit_keccak_receipt_entries_per_visit, expected);
        // Compare the same fixed packet as an ordinary bit-view component.
        let mut ordinary = keccak; ordinary.relation = Relation::R1cs { constraints: Layer::default() };
        let mut p2 = p.clone(); p2.components[id] = ordinary;
        let sparse = SparseProgram::from_rcs(&p2, Profile::default())?;
        assert_eq!(sparse.tensor.iter().filter(|e| e.component as usize == id).count() as u64, expected);
    }
    assert!(PreparedGeometry::new(&p, &["same".into(), "same".into(), "same".into()]).is_err());
    assert!(prepared.collect(&[], Scan::CountsOnly).is_err());
    let mut bad = p.components.iter().map(|c| vec![vec![0; c.witness_words as usize]]).collect::<Frames>();
    bad[0][0].pop(); assert!(prepared.collect(&bad, Scan::BooleanRetention).is_err());
    let mut native = fixtures().remove(2); native.left = vec![vec![packet()]];
    assert!(PreparedGeometry::new(&source(vec![native]), &["native_bit_map".into()]).is_err());
    println!("{}", json!({"oracle_passed":true,"dense_retention_cases":cases,"matrix_families":3,"keccak_receipts":2,"malformed_controls":4,"no_proof_run":true}));
    Ok(())
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4); parallel::init();
    assert_eq!(parallel::num_threads(), 4); assert_eq!(rayon::current_num_threads(), 4);
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() { return oracle(); }
    if args.len() != 4 || !matches!(args[0].as_str(), "extract" | "regenerate-plan") {
        return Err("[(extract|regenerate-plan) SOURCE_JSON (MESSAGE_WITNESS_JSON|PLAN_JSON) FRESH_OUTPUT]".into());
    }
    let output = PathBuf::from(&args[3]); if output.exists() { return Err("fresh output required".into()); }
    std::fs::create_dir_all(&output)?;
    let started = Instant::now(); let (program, names) = rcs::programs::evm::circuit::compile(&std::fs::read_to_string(&args[1])?, 0)?;
    let compile_ms = started.elapsed().as_secs_f64() * 1000.;
    // Archived frames are checked literally. A retained recipe is instead
    // executed unmodified by the frozen runtime, which checks every generated
    // piece and the complete local/public boundary before returning frames.
    let started = Instant::now();
    let (witness, validation) = if args[0] == "extract" {
        let witness: rcs::programs::evm::message_witness::MessageWitness = serde_json::from_slice(&std::fs::read(&args[2])?)?;
        let validation = rcs::programs::evm::message_witness::validate(&program, &names, &witness.claim, &witness.frames)?;
        (witness, validation)
    } else {
        let plan: rcs::programs::evm::message_plan::MessagePlan = serde_json::from_slice(&std::fs::read(&args[2])?)?;
        let execution = rcs::programs::evm::message_plan::execute(&program, &names, plan)?;
        (execution.witness, execution.report)
    };
    let generation_and_validation_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now(); let prepared = PreparedGeometry::new(&program.source, &names)?;
    let prepare_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now(); let geometry = prepared.collect(&witness.frames, Scan::BooleanRetention)?;
    let geometry_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(geometry.totals.visits, validation.total_visits as u64);
    assert_eq!(geometry.totals.source_words, validation.witness_words as u64);
    assert_eq!(geometry.totals.scalar_boolean_cells, validation.boolean_rows as u64);
    assert_eq!(geometry.totals.boolean_retention.as_ref().unwrap().violated_boolean_cells, 0);
    let file = std::fs::File::create(output.join("geometry.json"))?;
    let mut file = std::io::BufWriter::new(file);
    serde_json::to_writer_pretty(&mut file, &geometry)?;
    std::io::Write::flush(&mut file)?;
    std::fs::write(output.join("validation.json"), serde_json::to_vec_pretty(&validation)?)?;
    if args[0] == "regenerate-plan" {
        std::fs::write(output.join("message-witness.json"), serde_json::to_vec(&witness)?)?;
    }
    std::fs::write(output.join("report.json"), serde_json::to_vec_pretty(&json!({
        "scope":"constructed admitted-message witness validated under supplied exact source; not real block execution or a new proof",
        "operation":args[0],"source_path":args[1],"input_path":args[2],"compile_ms":compile_ms,
        "generation_and_validation_ms":generation_and_validation_ms,
        "geometry_prepare_ms":prepare_ms,"geometry_scan_ms":geometry_ms,"no_new_proof":true,"totals":geometry.totals}))?)?;
    println!("{}", json!({"validated_message":true,"output":output,"no_new_proof":true,"totals":geometry.totals}));
    Ok(())
}
