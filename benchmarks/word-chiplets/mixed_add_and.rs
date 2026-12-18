//! Complete old RCS/Rs64 versus direct word transport on identical ADD/AND bags.
//! Source fragmentation varies; family totals, frames, gates and receipt do not.
#[allow(dead_code)]
#[path = "old_new_add.rs"]
mod addition;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{
    Statement, Verifier,
    dsl::{Builder, Program as DslProgram},
    verifier::{BooleanBackend, Profile, pack_frames},
    word_chiplets::{
        dyadic::WordLayout,
        matrix::{AffineWord, ComponentMatrix, WordTerm},
        permutation::{
            ComponentPorts, PermutationPlan, PublicTuple, SchemaId, Side, TuplePort, TupleSchema,
        },
        protocol::{ADD_CARRY, BIT_AND, WordProgram},
        tiling::{ChipletId, ComponentImages, Invocation, Registry, Signature},
    },
};
use serde_json::{Value, json};
use std::{
    alloc::System,
    hash::{Hash, Hasher},
    path::PathBuf,
    time::Instant,
};
#[global_allocator]
static ALLOCATOR: System = System;
pub(crate) type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
pub(crate) type Frames = Vec<Vec<Vec<u64>>>;
pub(crate) const TOTAL: u32 = 1 << 18;
pub(crate) const PARTS: usize = 128;
pub(crate) const COMPONENTS: usize = 2 * PARTS + 1;
pub(crate) const ENTRY: usize = 1;
pub(crate) const NONCE: u64 = 0xfedcba9876543210;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
pub(crate) fn index(family: usize, ordinal: usize) -> usize {
    if family == 0 {
        if ordinal == 0 { 0 } else { ordinal + 1 }
    } else {
        PARTS + 1 + ordinal
    }
}
fn family(component: usize) -> Option<usize> {
    if component == ENTRY {
        None
    } else if component <= PARTS {
        Some(0)
    } else {
        Some(1)
    }
}
pub(crate) fn counts(layout: &str) -> Outcome<Vec<u32>> {
    let mut out = vec![0; COMPONENTS];
    out[ENTRY] = 1;
    for f in 0..2 {
        for p in 0..PARTS {
            out[index(f, p)] = match layout {
                "few_large" => {
                    if p == 0 {
                        TOTAL
                    } else {
                        0
                    }
                }
                "many_small" => TOTAL / PARTS as u32,
                "skewed" => {
                    if p == 0 {
                        3 * TOTAL / 4
                    } else {
                        let remaining = TOTAL / 4;
                        remaining / (PARTS as u32 - 1)
                            + u32::from(p - 1 < (remaining % (PARTS as u32 - 1)) as usize)
                    }
                }
                _ => return Err("unknown layout".into()),
            };
        }
        assert_eq!((0..PARTS).map(|p| out[index(f, p)]).sum::<u32>(), TOTAL);
    }
    Ok(out)
}
pub(crate) fn statement(counts: &[u32]) -> Statement {
    Statement {
        counts: counts.to_vec(),
        public_input: vec![NONCE],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    }
}
pub(crate) fn old_key() -> Outcome<(Verifier, Value)> {
    let started = Instant::now();
    let definitions = (0..COMPONENTS)
        .map(|component| match family(component) {
            None => Builder::new(1).finish(&[]).word_frame(),
            Some(0) => addition::old_add_definition(),
            Some(1) => {
                let mut builder = Builder::new(3);
                for bit in 0..64 {
                    builder.assert_bit_product(
                        builder.input(0).bit(bit),
                        builder.input(1).bit(bit),
                        builder.input(2).bit(bit),
                    );
                }
                builder.finish_permutation(&[])
            }
            _ => unreachable!(),
        })
        .collect();
    let source = DslProgram::compile(ENTRY as u32, definitions)?.source;
    assert_eq!(source.components.len(), COMPONENTS);
    for (i, component) in source.components.iter().enumerate() {
        if let Some(f) = family(i) {
            assert_eq!(component.witness_words, 3);
            assert_eq!(
                component.local_r1cs().unwrap().left.len(),
                if f == 0 { 65 } else { 64 }
            );
            assert!(component.left.is_empty() && component.right.is_empty());
        }
    }
    assert_eq!(
        source.components[ENTRY].right[0]
            .iter()
            .map(|w| w.evaluate(&[NONCE]))
            .collect::<Vec<_>>(),
        vec![0, 1, NONCE]
    );
    let source_ms = ms(started);
    let started = Instant::now();
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Default::default()
    };
    let key = Verifier::from_rcs(&source, profile)?;
    let metadata = json!({"source_build_ms":source_ms,"prepare_key_ms":ms(started),
        "program_id":format!("{:?}",key.program_id()),"components":COMPONENTS,"entry":ENTRY,
        "boolean_rows_per_component":{"ADD":65,"AND":64},
        "padded_boolean_rows_per_component":{"ADD":128,"AND":64},"profile":profile});
    Ok((key, metadata))
}
fn component(f: Option<usize>) -> ComponentImages {
    match f {
        None => ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 1,
                rows: vec![],
            },
            invocations: vec![],
        },
        Some(0) => ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 3,
                rows: vec![
                    AffineWord::column(0),
                    AffineWord::column(1),
                    AffineWord::column(2),
                    AffineWord::default(),
                    AffineWord::new(
                        0,
                        (0..3).map(|column| WordTerm {
                            column,
                            coefficient: 1,
                        }),
                    ),
                ],
            },
            invocations: vec![Invocation {
                chiplet: ADD_CARRY,
                image_rows: (0..5).collect(),
            }],
        },
        Some(1) => ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 3,
                rows: (0..3).map(AffineWord::column).collect(),
            },
            invocations: vec![Invocation {
                chiplet: BIT_AND,
                image_rows: (0..3).collect(),
            }],
        },
        _ => unreachable!(),
    }
}
pub(crate) fn word_key(counts: &[u32], mode: &str) -> Outcome<(WordProgram, Value)> {
    let started = Instant::now();
    let components: Vec<_> = (0..COMPONENTS).map(|i| component(family(i))).collect();
    let registry = Registry::new(vec![
        Signature {
            id: ADD_CARRY,
            ports: 5,
        },
        Signature {
            id: BIT_AND,
            ports: 3,
        },
    ])?;
    let layout = WordLayout::compile(&registry, &components, counts)?;
    let geometry = json!({"arithmetic_only":true,"primary_tiles":layout.primary().tiles(),
        "arithmetic_chiplet_shapes":layout.shapes()});
    let ports = (0..COMPONENTS)
        .map(|i| ComponentPorts {
            witness_words: if i == ENTRY { 1 } else { 3 },
            tuples: if i == ENTRY {
                vec![TuplePort {
                    side: Side::Receive,
                    schema: SchemaId(0),
                    fields: vec![AffineWord::column(0)],
                }]
            } else {
                vec![]
            },
        })
        .collect();
    let plan = PermutationPlan::new(
        vec![TupleSchema {
            id: SchemaId(0),
            words: 1,
        }],
        ports,
        counts.to_vec(),
        [
            vec![PublicTuple {
                schema: SchemaId(0),
                fields: vec![NONCE],
            }],
            vec![],
        ],
        [ChipletId(54), ChipletId(55)],
    )?;
    let context = format!("{:?}", plan.context_digest());
    let source_ms = ms(started);
    let started = Instant::now();
    let base = WordProgram::new_with_permutation(components, counts.to_vec(), plan)?;
    let key = match mode {
        "default" => base,
        "direct" => base.with_factored_opening(),
        "staged" => base.with_staged_native_bypass(),
        "repeated" => base.with_repeated_blocks()?,
        _ => return Err("unknown word opening mode".into()),
    };
    assert_eq!(key.committed_words(), 6 * TOTAL as usize + 1);
    Ok((
        key,
        json!({"source_and_geometry_build_ms":source_ms,"prepare_key_ms":ms(started),
        "source_components":COMPONENTS,"entry":ENTRY,"bus_context":context,"bus_live_counts":[0,1],
        "addition_ports":["a","b","sum","literal_zero","a_xor_b_xor_sum"],
        "and_ports":["a","b","a_and_b"],"geometry":geometry}),
    ))
}
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
pub(crate) fn witness(counts: &[u32], salt: usize) -> (Frames, String, f64) {
    let started = Instant::now();
    let (mut add, _, _) = addition::witness(TOTAL, salt);
    let additions = std::mem::take(&mut add[0]);
    let ands = (0..TOTAL)
        .map(|i| {
            let seed = (u64::from(i) + 1).wrapping_mul(0x632be59bd9b4e019)
                ^ (salt as u64).wrapping_mul(0xd1b54a32d192ed03);
            let a = mix(seed);
            let b = mix(seed ^ 0xabf319cb8d73e589);
            vec![a, b, a & b]
        })
        .collect::<Vec<_>>();
    let mut hash = std::hash::DefaultHasher::new();
    for rows in [&additions, &ands] {
        rows.hash(&mut hash);
    }
    NONCE.hash(&mut hash);
    let mut frames = vec![vec![]; COMPONENTS];
    for (f, rows) in [additions, ands].into_iter().enumerate() {
        let mut iter = rows.into_iter();
        for p in 0..PARTS {
            let component = index(f, p);
            frames[component] = iter.by_ref().take(counts[component] as usize).collect();
        }
        assert!(iter.next().is_none());
    }
    frames[ENTRY] = vec![vec![NONCE]];
    (frames, format!("{:016x}", hash.finish()), ms(started))
}
fn main() -> Outcome<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("FRESH_OUTPUT few_large|many_small|skewed".into());
    }
    let out = PathBuf::from(&args[0]);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(out.join("proofs"))?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let counts = counts(&args[1])?;
    let public = statement(&counts);
    let (old, old_meta) = old_key()?;
    let (word, word_meta) = word_key(&counts, "direct")?;
    let mut samples = vec![];
    for salt in 0..4 {
        let (frames, checksum, generation_ms) = witness(&counts, salt);
        for backend in if salt % 2 == 0 {
            ["old", "word"]
        } else {
            ["word", "old"]
        } {
            let started = Instant::now();
            let (proof, header, profile, packing_ms) = if backend == "old" {
                let packing = Instant::now();
                let (header, words) = pack_frames(old.program(), &frames, vec![])?;
                let packing_ms = ms(packing);
                assert_eq!(words.len(), 6 * TOTAL as usize + 1);
                (
                    old.prove_owned(&public, &header, words)?,
                    Some(header),
                    None,
                    Some(packing_ms),
                )
            } else {
                let (proof, profile) = word.prove_profiled(&frames)?;
                (proof, None, Some(profile), None)
            };
            let outer_ms = ms(started);
            let started = Instant::now();
            assert!(if let Some(h) = &header {
                old.verify(&public, h, &proof)
            } else {
                word.verify(&proof)
            });
            let verify_ms = ms(started);
            std::fs::write(
                out.join("proofs").join(format!("{backend}-{salt}.proof")),
                &proof,
            )?;
            samples.push(json!({"backend":backend,"salt":salt,"warmup":salt==0,"checksum_noncryptographic":checksum,
                "generation_ms":generation_ms,"outer_ms":outer_ms,"packing_ms":packing_ms,"verify_ms":verify_ms,
                "proof_bytes":proof.len(),"header":header,"profile":profile,"accepted":true}));
        }
    }
    let (frames, _, _) = witness(&counts, 1);
    let mut diagnostics = vec![];
    for backend in ["old", "word"] {
        let trace = trace_profile::Profile::default();
        let started = Instant::now();
        let (proof, header, profile) =
            tracing::subscriber::with_default(trace.clone(), || -> Outcome<_> {
                let _all = tracing::info_span!("Matched complete mixed ADD AND proof").entered();
                if backend == "old" {
                    let (header, words) = {
                        let _p = tracing::info_span!("Old primary packing").entered();
                        pack_frames(old.program(), &frames, vec![])?
                    };
                    let proof = {
                        let _p = tracing::info_span!("Old proof after packing").entered();
                        old.prove_owned(&public, &header, words)?
                    };
                    Ok((proof, Some(header), None))
                } else {
                    let (proof, profile) = word.prove_profiled(&frames)?;
                    Ok((proof, None, Some(profile)))
                }
            })?;
        let outer_ms = ms(started);
        assert_eq!(
            proof,
            std::fs::read(out.join("proofs").join(format!("{backend}-1.proof")))?,
            "diagnostic bytes"
        );
        assert!(if let Some(h) = header {
            old.verify(&public, &h, &proof)
        } else {
            word.verify(&proof)
        });
        diagnostics.push(json!({"backend":backend,"outer_ms":outer_ms,"byte_identical":true,"profile":profile,
            "span_totals":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}));
    }
    let mut negatives = vec![];
    for (name, component, column) in [
        ("wrong_add", index(0, 0), 2),
        ("wrong_and", index(1, 0), 2),
        ("wrong_nonce", ENTRY, 0),
    ] {
        let mut bad = frames.clone();
        bad[component][0][column] ^= 1;
        let (header, words) = pack_frames(old.program(), &bad, vec![])?;
        let old_bad = old.prove_owned(&public, &header, words)?;
        assert!(!old.verify(&public, &header, &old_bad));
        let word_bad = word.prove(&bad)?;
        assert!(!word.verify(&word_bad));
        std::fs::write(
            out.join("proofs").join(format!("false-old-{name}.proof")),
            old_bad,
        )?;
        std::fs::write(
            out.join("proofs").join(format!("false-word-{name}.proof")),
            word_bad,
        )?;
        negatives.push(json!({"reason":name,"old_rejected":true,"word_rejected":true}));
    }
    let report = json!({"scope":"matched complete old RCS/Rs64 versus direct word ADD/AND bags and identical entry receipt; no EVM/call-tree claim",
        "layout":args[1],"family_totals":{"ADD":TOTAL,"AND":TOTAL},"components_per_family":PARTS,
        "source_components":COMPONENTS,"entry_component":ENTRY,"counts":counts,"primary_words":6*TOTAL as usize+1,
        "entry_tuple":[0,1,NONCE],"relation_row_instances":129u64*u64::from(TOTAL),
        "old_padded_boolean_row_instances":192u64*u64::from(TOTAL),
        "allocator":"system","native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "warmups_per_backend":1,"fresh_measured_salts_per_backend":3,"sampled_complete_proofs":8,
        "diagnostic_complete_proofs":2,"diagnostic_byte_identical":2,"actual_false_proof_rejections":6,
        "log_inv_rate":1,"security":{"challenge_field_bits":128,"pinned_target_bits":125,
            "ood_grinding_bits":leanvm_verifier::OOD_GRINDING_BITS,"batch_grinding_bits":leanvm_verifier::BATCH_GRINDING_BITS},
        "old_key":old_meta,"word_key":word_meta,"samples":samples,"diagnostics":diagnostics,"negative_controls":negatives});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"layout":args[1],"sampled_complete_proofs":8,"diagnostic_byte_identical":2,"actual_false_proof_rejections":6})
    );
    Ok(())
}
