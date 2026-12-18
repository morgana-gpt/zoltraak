//! Complete canonical mock proofs, with isolated final-opening diagnostics.
use primitives::field::F64;
use rcs::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    protocol::{ADD_CARRY, BIT_AND, FIELD_MUL, WordProgram},
    tiling::{ComponentImages, Invocation},
};
use serde_json::{Value, json};
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::Instant,
};
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const COMPONENTS: usize = 256;
const COEFFICIENT: u64 = 1 << 63;
const CONSTANT: u64 = 7;

fn scaled(column: u32, coefficient: u64) -> WordTerm {
    WordTerm {
        column,
        coefficient,
    }
}
fn component(family: usize) -> ComponentImages {
    let first = || AffineWord::new(CONSTANT, [scaled(0, COEFFICIENT)]);
    let mut rows = vec![first(), AffineWord::column(1), AffineWord::column(2)];
    if family == 2 {
        rows.push(AffineWord::column(3));
        rows.push(AffineWord::new(
            CONSTANT,
            [scaled(0, COEFFICIENT), scaled(1, 1), scaled(2, 1)],
        ));
    }
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: if family == 2 { 4 } else { 3 },
            rows,
        },
        invocations: vec![Invocation {
            chiplet: [FIELD_MUL, BIT_AND, ADD_CARRY][family],
            image_rows: (0..if family == 2 { 5 } else { 3 }).collect(),
        }],
    }
}
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}
fn record(family: usize, index: usize, salt: u64) -> Vec<u64> {
    let raw = mix(0x7a6f6c747261616b
        ^ (family as u64).wrapping_mul(0x94d049bb133111eb)
        ^ index as u64
        ^ mix(salt));
    let b = mix(0xd1b54a32d192ed03 ^ index as u64 ^ mix(salt.wrapping_mul(0xd1b54a32d192ed03)));
    let a = (F64(COEFFICIENT) * F64(raw)).0 ^ CONSTANT;
    let result = match family {
        0 => (F64(a) * F64(b)).0,
        1 => a & b,
        _ => a.wrapping_add(b),
    };
    let mut row = vec![raw, b, result];
    if family == 2 {
        row.push(((a as u128 + b as u128) >> 64) as u64);
    }
    row
}
pub(crate) struct Fixture {
    pub name: String,
    pub totals: [u32; 3],
    pub components: Vec<ComponentImages>,
    pub counts: Vec<u32>,
    pub program: WordProgram,
}
impl Fixture {
    fn new(base: u32, composition: &str) -> Outcome<Self> {
        Self::with_layout(base, composition, "few_big")
    }
    pub(crate) fn with_layout(base: u32, composition: &str, layout: &str) -> Outcome<Self> {
        let mut totals = [base; 3];
        if composition == "field_only" {
            totals = [base, 0, 0];
        } else if composition != "equal" {
            let dominant = match composition {
                "field_dominant" => 0,
                "and_dominant" => 1,
                "add_dominant" => 2,
                _ => return Err("unknown composition".into()),
            };
            totals = [3 * base / 16; 3];
            totals[dominant] = 3 * base - 2 * (3 * base / 16);
        }
        let components: Vec<_> = (0..3)
            .flat_map(|family| (0..COMPONENTS).map(move |_| component(family)))
            .collect();
        if !matches!(layout, "few_big" | "many_tiny") {
            return Err("unknown source layout".into());
        }
        let counts: Vec<_> = (0..3)
            .flat_map(|family| {
                (0..COMPONENTS).map(move |i| {
                    if layout == "few_big" {
                        if i == 0 { totals[family] } else { 0 }
                    } else {
                        totals[family] / COMPONENTS as u32
                            + u32::from(i < (totals[family] % COMPONENTS as u32) as usize)
                    }
                })
            })
            .collect();
        let program = WordProgram::new(components.clone(), counts.clone())?;
        Ok(Self {
            name: format!("n{base}_{composition}_{layout}"),
            totals,
            components,
            counts,
            program,
        })
    }
    pub(crate) fn frames(&self, salt: u64) -> Frames {
        let mut offsets = [0usize; 3];
        self.counts
            .iter()
            .enumerate()
            .map(|(component, &count)| {
                let family = component / COMPONENTS;
                let start = offsets[family];
                offsets[family] += count as usize;
                (0..count as usize)
                    .map(|i| record(family, start + i, salt))
                    .collect()
            })
            .collect()
    }
}
fn checksum(value: &impl Hash) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
fn save(path: &Path, value: &Value) -> Outcome<()> {
    std::fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
fn opening(profile: &Value) -> Option<&Value> {
    profile.as_object()?.values().find(|value| {
        value.get("product_sumcheck_ms").is_some() && value.get("pcs_opening_ms").is_some()
    })
}
fn check_opening(profile: &Value, required: bool) -> Outcome<()> {
    let Some(inner) = opening(profile) else {
        return if required {
            Err("missing final opening profile".into())
        } else {
            Ok(())
        };
    };
    let accounted: f64 = [
        "table_preparation_ms",
        "product_sumcheck_ms",
        "claim_preparation_ms",
        "pcs_opening_ms",
        "cleanup_ms",
    ]
    .iter()
    .map(|key| inner[*key].as_f64().unwrap())
    .sum();
    let total = inner["total_ms"].as_f64().unwrap();
    let outer = profile["sumcheck_and_pcs_opening_ms"].as_f64().unwrap();
    if accounted > total + 0.02 || total > outer + 0.02 {
        return Err("inconsistent nonoverlapping final-opening timers".into());
    }
    Ok(())
}
fn sample(
    fixture: &Fixture,
    phase: &str,
    round: usize,
    out: &Path,
    required: bool,
) -> Outcome<Value> {
    let started = Instant::now();
    let frames = fixture.frames(round as u64);
    let generation_ms = started.elapsed().as_secs_f64() * 1000.;
    let input_checksum = checksum(&frames);
    let started = Instant::now();
    let (proof, profile) = fixture.program.prove_profiled(&frames)?;
    let prove_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let accepted = fixture.program.verify(&proof);
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    if !accepted {
        return Err("complete mock proof rejected".into());
    }
    let profile = serde_json::to_value(profile)?;
    check_opening(&profile, required)?;
    let path = out
        .join("proofs")
        .join(format!("{phase}-{}-{round}.proof", fixture.name));
    std::fs::write(&path, &proof)?;
    let result = json!({"phase":phase,"round":round,"fixture":fixture.name,"family_totals":fixture.totals,
        "input_checksum_noncryptographic":input_checksum,"generation_ms":generation_ms,"prove_ms":prove_ms,
        "verify_ms":verify_ms,"accepted":true,"proof_bytes":proof.len(),"proof_file":path,
        "primary_words":fixture.program.committed_words(),"profile":profile});
    eprintln!(
        "{}",
        json!({"phase":phase,"round":round,"fixture":fixture.name,"prove_ms":prove_ms})
    );
    Ok(result)
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("OUT ROUNDS REQUIRE_PROFILE(0|1)".into());
    }
    let out = PathBuf::from(&args[1]);
    let rounds: usize = args[2].parse()?;
    let required = match args[3].as_str() {
        "0" => false,
        "1" => true,
        _ => return Err("bad profile flag".into()),
    };
    if rounds == 0 || rounds > 10 || out.exists() {
        return Err("use a fresh output and 1..10 rounds".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    if std::env::var("RAYON_NUM_THREADS").ok().as_deref() != Some("4") {
        return Err("RAYON_NUM_THREADS must be 4".into());
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build_global()?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let cases = [
        Fixture::new(4096, "equal")?,
        Fixture::new(65536, "equal")?,
        Fixture::new(65536, "field_dominant")?,
        Fixture::new(65536, "and_dominant")?,
        Fixture::new(65536, "add_dominant")?,
    ];
    for fixture in &cases {
        save(
            &out.join(format!("source-{}.json", fixture.name)),
            &json!({"components":fixture.components,"counts":fixture.counts}),
        )?;
    }
    let mut samples = Vec::new();
    for fixture in &cases {
        samples.push(sample(fixture, "warmup", 0, &out, required)?);
    }
    for round in 1..=rounds {
        for position in 0..cases.len() {
            let fixture = &cases[(position + round - 1) % cases.len()];
            samples.push(sample(fixture, "measured", round, &out, required)?);
            save(&out.join("samples.json"), &json!(samples))?;
        }
    }
    let mut diagnostics = Vec::new();
    for fixture in [&cases[1], &cases[2]] {
        let frames = fixture.frames(1);
        let trace = trace_profile::Profile::default();
        let (proof, profile) = tracing::subscriber::with_default(trace.clone(), || {
            let _span = tracing::info_span!("Word opening diagnostic").entered();
            fixture.program.prove_profiled(&frames)
        })?;
        assert!(fixture.program.verify(&proof));
        let original = std::fs::read(
            out.join("proofs")
                .join(format!("measured-{}-1.proof", fixture.name)),
        )?;
        assert_eq!(proof, original, "diagnostic tracing changed the proof");
        diagnostics.push(
            json!({"fixture":fixture.name,"accepted":true,"proof_matches_measured_round":1,
            "scope":"separate diagnostic pass; inclusive/exclusive wall spans, not worker CPU sums",
            "profile":profile,"span_totals":trace.report(),"span_paths":trace.tree_report()}),
        );
    }
    save(
        &out.join("report.json"),
        &json!({"scope":"complete canonical single-Add mock programs; product sumcheck and PCS phases; no EVM execution claim",
        "allocator":"system","backend_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "rounds":rounds,"warmups_per_case":1,"active_source_components":3,"registered_source_components":768,
        "families":["FieldMul64","And64","uniform Add64"],"driver_commit":option_env!("BENCHMARK_DRIVER_COMMIT"),
        "runtime_commit":option_env!("BENCHMARK_LIBRARY_COMMIT"),"require_opening_profile":required,
        "samples":samples,"diagnostics":diagnostics}),
    )?;
    Ok(())
}
