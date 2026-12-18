//! Bounded connected generation/admission/affine decomposition, no prover timing.
#[path = "evm_loop_trace.rs"]
mod trace;
use primitives::field::F64;
use rcs::{K, dsl::word, word_chiplets::matrix::AffineWord};
use serde_json::json;
use std::{collections::BTreeMap, hint::black_box, path::Path, time::Instant};

fn elapsed(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn affine<F: Fn(u64, u64) -> u64>(value: &AffineWord, frame: &[u64], mul: &F) -> u64 {
    value.terms.iter().fold(value.constant, |sum, term| {
        sum ^ mul(term.coefficient, frame[term.column as usize])
    })
}
fn scan<F: Fn(u64, u64) -> u64>(
    compiled: &[word::Compiled],
    frames: &trace::Frames,
    mul: F,
) -> u64 {
    let mut checksum = 0;
    for (component, visits) in compiled.iter().zip(frames) {
        for frame in visits {
            for value in component
                .chiplets()
                .iter()
                .flat_map(|call| &call.ports)
                .chain(component.sends().iter().flatten())
                .chain(component.receives().iter().flatten())
            {
                checksum ^= affine(value, black_box(frame), &mul);
            }
        }
    }
    black_box(checksum)
}
fn main() -> trace::Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("CATALOGUE OUTPUT ITERATIONS".into());
    }
    let out = Path::new(&args[1]);
    std::fs::create_dir_all(out)?;
    let iterations: u32 = args[2].parse()?;
    let compiled = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let mut samples = vec![];
    let mut inventory = BTreeMap::new();
    for round in 0..4 {
        let start = Instant::now();
        let witness = trace::generate(&compiled, iterations, 101 + round)?;
        let full_trace_ms = elapsed(start);
        let mut source_ms = 0.0;
        let mut admission_ms = 0.0;
        let mut trace_projection_ms = 0.0;
        let mut primary_words = 0;
        for (component, visits) in compiled.iter().zip(&witness.frames) {
            let start = Instant::now();
            for frame in visits {
                let execution =
                    component.generate(black_box(&frame[..component.source().inputs.len()]))?;
                assert_eq!(&execution.frame, frame);
                black_box(execution);
            }
            source_ms += elapsed(start);
            let start = Instant::now();
            for frame in visits {
                assert!(component.check_native_relations(black_box(frame))?);
            }
            admission_ms += elapsed(start);
            let start = Instant::now();
            for frame in visits {
                black_box(component.source_trace(black_box(frame))?);
            }
            trace_projection_ms += elapsed(start);
            if round == 0 && !visits.is_empty() {
                let views: Vec<_> = component
                    .chiplets()
                    .iter()
                    .flat_map(|call| &call.ports)
                    .chain(component.sends().iter().flatten())
                    .chain(component.receives().iter().flatten())
                    .collect();
                let terms = views.iter().map(|view| view.terms.len()).sum::<usize>();
                let unit_terms = views
                    .iter()
                    .flat_map(|view| &view.terms)
                    .filter(|term| term.coefficient == 1)
                    .count();
                inventory.insert(component.source().name.clone(), json!({"visits":visits.len(),
                    "primary_words_per_visit":component.witness_words(),"linear_views_per_visit":views.len(),
                    "terms_per_visit":terms,"unit_terms_per_visit":unit_terms,
                    "native_field_product_checks_per_visit":component.chiplets().iter().filter(|call|call.signature==word::Signature::FieldMul64).count()}));
            }
            primary_words += visits.len() * component.witness_words();
        }
        let start = Instant::now();
        let portable = scan(&compiled, &witness.frames, |a, b| (K(a) * K(b)).0);
        let portable_affine_ms = elapsed(start);
        let start = Instant::now();
        let native = scan(&compiled, &witness.frames, |a, b| (F64(a) * F64(b)).0);
        let native_affine_ms = elapsed(start);
        let start = Instant::now();
        let units = scan(&compiled, &witness.frames, |a, b| {
            if a == 1 { b } else { (F64(a) * F64(b)).0 }
        });
        let native_unit_affine_ms = elapsed(start);
        assert_eq!(portable, native);
        assert_eq!(portable, units);
        samples.push(json!({"round":round,"warmup":round==0,"salt":101+round,
            "opcode_visits":witness.opcode_visits,"primary_words":primary_words,
            "full_trace_ms":full_trace_ms,"generate_replay_ms":source_ms,
            "admission_replay_ms":admission_ms,"source_trace_projection_ms":trace_projection_ms,
            "portable_affine_scan_ms":portable_affine_ms,"native_affine_scan_ms":native_affine_ms,
            "native_unit_affine_scan_ms":native_unit_affine_ms,"equal_affine_checksums":true}));
    }
    let report = json!({"scope":"Unchanged complete connected EVM trace plus actual visit replay and isolated affine-operand scan; no changed production code, no proving comparison",
        "iterations":iterations,"samples":samples,"component_inventory":inventory,
        "native_workers":parallel::num_threads(),"allocator":"system"});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
