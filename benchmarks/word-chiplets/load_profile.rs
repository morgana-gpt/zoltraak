//! Complete accepted mock proofs and separate public-tiling diagnostics.
#[cfg(feature = "audit-jemalloc")]
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
use primitives::field::F64;
use rcs::word_chiplets::{
    dyadic::{DyadicChipletShape, SecondaryTile, WordLayout},
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    primary::{PrimaryLayout, intervals},
    protocol::{self, BIT_AND, FIELD_MUL, WordProgram},
    relations::{Add64Layout, AddExit},
    tiling::*,
};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    hash::{Hash, Hasher},
    hint::black_box,
    path::PathBuf,
    time::Instant,
};

type Frames = Vec<Vec<Vec<u64>>>;
type Images = Vec<Vec<Vec<u64>>>;
const COMPONENTS_PER_FAMILY: usize = 256;
const COEFFICIENT: u64 = 1 << 63;
const CONSTANT: u64 = 7;

struct Fixture {
    name: String,
    components: Vec<ComponentImages>,
    counts: Vec<u32>,
    frames: Frames,
    program: WordProgram,
    metadata: Value,
}

fn policy() -> Add64Layout {
    Add64Layout {
        initial_carry: Some(false),
        exit: AddExit::Modular,
    }
}
fn ids() -> [ChipletId; 3] {
    [FIELD_MUL, BIT_AND, protocol::addition_chiplet(policy())]
}

fn registry() -> Registry {
    let mut signatures = vec![
        Signature {
            id: FIELD_MUL,
            ports: 3,
        },
        Signature {
            id: BIT_AND,
            ports: 3,
        },
    ];
    for initial_carry in [None, Some(false), Some(true)] {
        for exit in [AddExit::Continue, AddExit::Modular, AddExit::BindBoolean] {
            signatures.push(Signature {
                id: protocol::addition_chiplet(Add64Layout {
                    initial_carry,
                    exit,
                }),
                ports: 4,
            });
        }
    }
    signatures.extend([
        Signature {
            id: protocol::NARROW_MUL21,
            ports: 3,
        },
        Signature {
            id: protocol::MASK_LOW_PREFIX,
            ports: 2,
        },
        Signature {
            id: protocol::MASK_LEFT_RETAINED,
            ports: 2,
        },
        Signature {
            id: protocol::SHIFT_LEFT,
            ports: 3,
        },
        Signature {
            id: protocol::SHIFT_RIGHT,
            ports: 3,
        },
        Signature {
            id: protocol::CODE_BYTE,
            ports: 6,
        },
    ]);
    Registry::new(signatures).unwrap()
}

fn component(family: usize) -> ComponentImages {
    let mut rows = vec![
        AffineWord::new(
            CONSTANT,
            [WordTerm {
                column: 0,
                coefficient: COEFFICIENT,
            }],
        ),
        AffineWord::column(1),
        AffineWord::column(2),
    ];
    if family == 2 {
        rows.push(AffineWord::default());
    }
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 3,
            rows,
        },
        invocations: vec![Invocation {
            chiplet: ids()[family],
            image_rows: (0..if family == 2 { 4 } else { 3 }).collect(),
        }],
    }
}

fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
    value ^ (value >> 31)
}

fn record(family: usize, index: usize) -> [u64; 3] {
    salted_record(family, index, 0)
}

fn salted_record(family: usize, index: usize, salt: u64) -> [u64; 3] {
    let raw = mix(0x7a6f6c747261616b
        ^ (family as u64).wrapping_mul(0x94d049bb133111eb)
        ^ index as u64
        ^ mix(salt));
    let b = mix(0xd1b54a32d192ed03
        ^ (index as u64).wrapping_mul(0x9e3779b97f4a7c15)
        ^ mix(salt.wrapping_mul(0xd1b54a32d192ed03)));
    let a = (F64(COEFFICIENT) * F64(raw)).0 ^ CONSTANT;
    let c = match family {
        0 => (F64(a) * F64(b)).0,
        1 => a & b,
        _ => a.wrapping_add(b),
    };
    [raw, b, c]
}

fn round_input(fixture: &mut Fixture, salt: u64) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for family in 0..3 {
        let range = family * COMPONENTS_PER_FAMILY..(family + 1) * COMPONENTS_PER_FAMILY;
        let first = range
            .clone()
            .find(|&i| !fixture.frames[i].is_empty())
            .unwrap();
        fixture.frames[first][0] = salted_record(family, 0, salt).to_vec();
        let total = fixture.metadata["family_totals"][family].as_u64().unwrap() as u32;
        total.hash(&mut hash);
        for component in range {
            for frame in &fixture.frames[component] {
                let row: [u64; 3] = frame.as_slice().try_into().unwrap();
                row.hash(&mut hash);
            }
        }
    }
    hash.finish()
}

fn balanced(total: u32, parts: usize) -> Vec<u32> {
    (0..parts)
        .map(|i| total / parts as u32 + u32::from(i < total as usize % parts))
        .collect()
}

fn distribution(total: u32, kind: &str) -> Vec<u32> {
    let mut counts = vec![0; COMPONENTS_PER_FAMILY];
    match kind {
        "few_big" => counts[0] = total,
        "balanced" => counts[..16].copy_from_slice(&balanced(total, 16)),
        "many_tiny" => counts.copy_from_slice(&balanced(total, COMPONENTS_PER_FAMILY)),
        "skewed" => {
            counts[0] = total * 7 / 8;
            let remainder = total - counts[0];
            counts[1..129].copy_from_slice(&balanced(remainder, 128));
        }
        _ => unreachable!(),
    }
    counts
}

fn fixture(
    base: u32,
    composition: &str,
    distribution_kind: &str,
    extra_unvisited: usize,
) -> Result<Fixture, Box<dyn std::error::Error>> {
    let generation = Instant::now();
    let mut totals = [base; 3];
    if composition != "equal" {
        let dominant = match composition {
            "field_dominant" => 0,
            "and_dominant" => 1,
            "add_dominant" => 2,
            _ => unreachable!(),
        };
        totals = [3 * base / 16; 3];
        totals[dominant] = 3 * base - totals[(dominant + 1) % 3] - totals[(dominant + 2) % 3];
    }
    let mut components = Vec::new();
    let mut counts = Vec::new();
    let mut frames = Vec::new();
    let mut logical_hash = std::collections::hash_map::DefaultHasher::new();
    for (family, &total) in totals.iter().enumerate() {
        total.hash(&mut logical_hash);
        let mut offset = 0usize;
        for count in distribution(total, distribution_kind) {
            components.push(component(family));
            counts.push(count);
            let local: Vec<_> = (offset..offset + count as usize)
                .map(|i| {
                    let row = record(family, i);
                    row.hash(&mut logical_hash);
                    row.to_vec()
                })
                .collect();
            frames.push(local);
            offset += count as usize;
        }
        assert_eq!(offset, total as usize);
    }
    for i in 0..extra_unvisited {
        components.push(component(i % 3));
        counts.push(0);
        frames.push(vec![]);
    }
    let registry = registry();
    let layout = WordLayout::compile(&registry, &components, &counts)?;
    let occupancy: Vec<_> = layout.shapes().iter().map(|shape| json!({"chiplet":shape.signature.id.0,"ports":shape.signature.ports,
        "live":shape.live_instances,"padded":shape.padded_instances,"occupancy":shape.live_instances as f64 / shape.padded_instances as f64,
        "secondary_tiles":shape.tiles.len()})).collect();
    let name = format!("n{base}_{composition}_{distribution_kind}_unused{extra_unvisited}");
    let started = Instant::now();
    let program = WordProgram::new(components.clone(), counts.clone())?;
    let key_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(program.committed_words(), 9 * base as usize);
    let metadata = json!({"name":name,"base_visits_per_family":base,"composition":composition,"distribution":distribution_kind,
        "family_totals":totals,"relation_invocations":3*base,"primary_words":program.committed_words(),
        "source_components":components.len(),"active_source_components":counts.iter().filter(|&&n|n!=0).count(),"extra_unvisited":extra_unvisited,
        "logical_input_checksum_noncryptographic":format!("{:016x}",logical_hash.finish()),"source_counts":counts,
        "declared_matrix_nonzeros":3*components.len(),"live_matrix_nonzero_applications":9*base,
        "declared_affine_constants":components.len(),"live_affine_constant_applications":3*base,
        "primary_tiles":layout.primary().tiles().len(),"occupancy":occupancy,
        "generation_and_key_ms":generation.elapsed().as_secs_f64()*1000.,"key_ms":key_ms});
    Ok(Fixture {
        name,
        components,
        counts,
        frames,
        program,
        metadata,
    })
}

fn matrix_only(fixture: &Fixture) -> Images {
    for (component, (frames, &count)) in fixture
        .components
        .iter()
        .zip(fixture.frames.iter().zip(&fixture.counts))
    {
        assert_eq!(frames.len(), count as usize);
        assert!(
            frames
                .iter()
                .all(|row| row.len() == component.matrix.witness_words as usize)
        );
    }
    fixture
        .components
        .iter()
        .zip(&fixture.frames)
        .map(|(component, frames)| {
            component
                .matrix
                .rows
                .iter()
                .map(|row| {
                    frames
                        .iter()
                        .map(|frame| {
                            row.terms.iter().fold(row.constant, |sum, term| {
                                sum ^ if term.coefficient == 1 {
                                    frame[term.column as usize]
                                } else {
                                    (F64(term.coefficient) * F64(frame[term.column as usize])).0
                                }
                            })
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn gather_only(fixture: &Fixture, layout: &WordLayout<'_>, images: &Images) -> Vec<DenseChiplet> {
    layout
        .shapes()
        .iter()
        .map(|shape| {
            let mut ports =
                vec![vec![0; shape.padded_instances]; usize::from(shape.signature.ports)];
            for tile in &shape.tiles {
                let invocation = &fixture.components[tile.component as usize].invocations
                    [tile.invocation as usize];
                let size = 1usize << tile.visit_log;
                for (out, &row) in ports.iter_mut().zip(&invocation.image_rows) {
                    out[tile.dense_offset..tile.dense_offset + size].copy_from_slice(
                        &images[tile.component as usize][row as usize]
                            [tile.visit_start as usize..tile.visit_start as usize + size],
                    );
                }
            }
            DenseChiplet {
                id: shape.signature.id,
                ports,
            }
        })
        .collect()
}

/// Diagnostic replica of SECONDARY descriptor construction only: no primary
/// plan or matrix validation. Its output is checked against production shapes.
fn secondary_plan(fixture: &Fixture, registry: &Registry) -> Vec<DyadicChipletShape> {
    let mut shapes: Vec<_> = registry
        .signatures()
        .iter()
        .map(|&signature| DyadicChipletShape {
            signature,
            live_instances: 0,
            padded_instances: 1,
            tiles: vec![],
        })
        .collect();
    for (component, (source, &count)) in fixture.components.iter().zip(&fixture.counts).enumerate()
    {
        for (invocation, call) in source.invocations.iter().enumerate() {
            let index = registry
                .signatures()
                .binary_search_by_key(&call.chiplet, |s| s.id)
                .unwrap();
            for block in intervals(count) {
                shapes[index].tiles.push(SecondaryTile {
                    component: component as u32,
                    invocation: invocation as u32,
                    visit_start: block.start,
                    visit_log: block.log_size,
                    dense_offset: 0,
                });
            }
        }
    }
    for shape in &mut shapes {
        shape.tiles.sort_unstable_by_key(|t| {
            (
                Reverse(t.visit_log),
                t.component,
                t.invocation,
                t.visit_start,
            )
        });
        for tile in &mut shape.tiles {
            tile.dense_offset = shape.live_instances;
            shape.live_instances += 1usize << tile.visit_log;
        }
        shape.padded_instances = shape.live_instances.max(1).next_power_of_two();
    }
    shapes
}

fn measure<T>(runs: &mut Vec<Value>, stage: &str, round: usize, f: impl FnOnce() -> T) {
    let started = Instant::now();
    let value = f();
    black_box(&value);
    let wall = started.elapsed().as_secs_f64() * 1000.;
    let release = Instant::now();
    drop(value);
    let release_ms = release.elapsed().as_secs_f64() * 1000.;
    if round != 0 {
        runs.push(json!({"stage":stage,"round":round,"wall_ms":wall,"release_ms":release_ms}));
    }
}

fn diagnostics(fixture: &Fixture, repeats: usize) -> Value {
    let registry = registry();
    let layout = WordLayout::compile(&registry, &fixture.components, &fixture.counts).unwrap();
    let widths: Vec<_> = fixture
        .components
        .iter()
        .map(|c| c.matrix.witness_words)
        .collect();
    let images = matrix_only(fixture);
    assert_eq!(
        gather_only(fixture, &layout, &images),
        layout.materialize(&fixture.frames).unwrap()
    );
    assert_eq!(secondary_plan(fixture, &registry), layout.shapes());
    let mut runs = vec![];
    for round in 0..=repeats {
        measure(&mut runs, "primary_layout_compile", round, || {
            PrimaryLayout::compile(&widths, &fixture.counts).unwrap()
        });
        measure(&mut runs, "secondary_plan_reference", round, || {
            secondary_plan(fixture, &registry)
        });
        measure(&mut runs, "production_layout_compile", round, || {
            WordLayout::compile(&registry, &fixture.components, &fixture.counts).unwrap()
        });
        measure(&mut runs, "primary_word_pack", round, || {
            layout.pack_primary(&fixture.frames).unwrap()
        });
        measure(&mut runs, "matrix_only_reference", round, || {
            matrix_only(fixture)
        });
        measure(&mut runs, "secondary_gather_only", round, || {
            gather_only(fixture, &layout, &images)
        });
        measure(&mut runs, "production_fused_matrix_gather", round, || {
            layout.materialize(&fixture.frames).unwrap()
        });
        measure(&mut runs, "unfused_matrix_then_gather", round, || {
            let image = matrix_only(fixture);
            gather_only(fixture, &layout, &image)
        });
    }
    json!({"case":fixture.name,"scope":"unfused diagnostic stages include allocation; release separated; secondary_plan_reference is descriptor-only reference, production_layout_compile also validates matrices", "runs":runs})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err(
            "OUT BASE_COUNTS_CSV [ROUNDS=3] [WORKERS=4] [MICRO_REPEATS=15] [smoke|full]".into(),
        );
    }
    let out = PathBuf::from(&args[0]);
    std::fs::create_dir_all(&out)?;
    let bases: Vec<u32> = args[1]
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let rounds: usize = args.get(2).map_or("3", String::as_str).parse()?;
    let workers: usize = args.get(3).map_or("4", String::as_str).parse()?;
    let micros: usize = args.get(4).map_or("15", String::as_str).parse()?;
    let smoke = args.get(5).is_some_and(|s| s == "smoke");
    assert!(
        !bases.is_empty()
            && bases.iter().all(|&n| n > 0 && n <= 262144)
            && rounds > 0
            && workers > 0
            && micros > 0
    );
    parallel::set_num_threads(workers);
    parallel::init();
    let mut fixtures = vec![];
    for base in bases {
        for composition in if smoke {
            vec!["equal"]
        } else {
            vec!["equal", "and_dominant", "field_dominant", "add_dominant"]
        } {
            let distributions = if composition == "field_dominant" || composition == "add_dominant"
            {
                vec!["few_big"]
            } else {
                vec!["few_big", "balanced", "many_tiny", "skewed"]
            };
            for distribution in distributions {
                fixtures.push(fixture(base, composition, distribution, 0)?);
            }
        }
        fixtures.push(fixture(
            base,
            "equal",
            "balanced",
            if smoke { 48 } else { 3072 },
        )?);
    }
    for f in &fixtures {
        for g in fixtures.iter().filter(|g| {
            g.metadata["base_visits_per_family"] == f.metadata["base_visits_per_family"]
                && g.metadata["composition"] == f.metadata["composition"]
        }) {
            assert_eq!(
                f.metadata["logical_input_checksum_noncryptographic"],
                g.metadata["logical_input_checksum_noncryptographic"]
            );
        }
    }
    std::fs::write(
        out.join("fixtures.json"),
        serde_json::to_vec_pretty(&fixtures.iter().map(|f| &f.metadata).collect::<Vec<_>>())?,
    )?;
    let mut micro = vec![];
    for fixture in &fixtures {
        micro.push(diagnostics(fixture, micros));
        std::fs::write(out.join("tiling.json"), serde_json::to_vec_pretty(&micro)?)?;
    }
    let mut proofs = vec![];
    let mut round_hashes = std::collections::BTreeMap::new();
    for round in 0..=rounds {
        for index in 0..fixtures.len() {
            let position = (index + round) % fixtures.len();
            let f = &mut fixtures[position];
            let checksum = round_input(f, round as u64);
            let key = (
                f.metadata["base_visits_per_family"].as_u64().unwrap(),
                f.metadata["composition"].as_str().unwrap().to_owned(),
                round,
            );
            if let Some(previous) = round_hashes.insert(key, checksum) {
                assert_eq!(previous, checksum);
            }
            let started = Instant::now();
            let (proof, profile) = f.program.prove_profiled(&f.frames)?;
            let outer_ms = started.elapsed().as_secs_f64() * 1000.;
            let started = Instant::now();
            assert!(
                f.program.verify(&proof),
                "complete proof rejected: {}",
                f.name
            );
            let verify_ms = started.elapsed().as_secs_f64() * 1000.;
            let cleanup = outer_ms - profile.total_ms;
            assert!(cleanup >= -0.001);
            let run = json!({"case":f.name,"round":round,"warmup":round==0,"round_salt":round,
                "logical_input_checksum_noncryptographic":format!("{checksum:016x}"),"outer_prove_ms":outer_ms,"verify_ms":verify_ms,
                "return_cleanup_ms":cleanup.max(0.),"proof_bytes":proof.len(),"accepted":true,"profile":profile});
            if round == 1 {
                std::fs::write(out.join(format!("{}.proof", f.name)), &proof)?;
            }
            eprintln!(
                "{}",
                json!({"stage":"proof","case":f.name,"round":round,"outer_prove_ms":outer_ms,"verify_ms":verify_ms})
            );
            proofs.push(run);
            std::fs::write(
                out.join("proof-runs.json"),
                serde_json::to_vec_pretty(&proofs)?,
            )?;
        }
    }
    let f = &fixtures[0];
    let mut negatives = 0;
    for family in 0..3 {
        let mut wrong = f.frames.clone();
        let source = (family * COMPONENTS_PER_FAMILY..(family + 1) * COMPONENTS_PER_FAMILY)
            .find(|&i| !wrong[i].is_empty())
            .unwrap();
        wrong[source][0][2] ^= 1;
        let proof = f.program.prove(&wrong)?;
        assert!(!f.program.verify(&proof));
        negatives += 1;
    }
    let report = json!({"scope":"complete accepted mock WordProgram proofs, not EVM workloads; system vs jemalloc compile-time selection; same per-family logical records across source partitions",
        "workers":parallel::num_threads(),"rayon_threads":rayon::current_num_threads(),"allocator":if cfg!(feature="audit-jemalloc"){"configured_jemalloc"}else{"system"},
        "rounds":rounds,"micro_repeats":micros,"case_count":fixtures.len(),"invalid_result_proofs_rejected":negatives,
        "fixtures":fixtures.iter().map(|f|&f.metadata).collect::<Vec<_>>(),"proofs":proofs,"tiling":micro});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"finished":true,"cases":fixtures.len(),"measured_proofs":rounds*fixtures.len(),"negatives":negatives})
    );
    Ok(())
}
