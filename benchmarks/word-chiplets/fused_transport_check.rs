//! Complete keyed fused-transport checks; no timing or default-mode claim.
#[path = "staged_check.rs"]
mod fixtures;
#[path = "keccak_adapter_check.rs"]
mod keccak_cases;
#[path = "packed_frontier_check.rs"]
mod long;
use primitives::field::F128;
use rcs::{
    Digest, E, K,
    word_chiplets::{
        bit_bridge::{self, RingMap},
        dyadic::WordLayout,
        protocol::WordProgram,
        staged::{self, NativeEvaluations},
        word_opening::{WordProverSession, WordVerifierSession},
    },
};
use serde_json::json;
use std::path::{Path, PathBuf};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const DOMAIN: Digest = Digest([0xd3; 32]);
fn context(n: usize, zero_coefficient: bool) -> Digest {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&(n as u64).to_le_bytes());
    bytes[8] = u8::from(zero_coefficient);
    Digest(bytes)
}
fn native(x: E) -> F128 {
    F128::new(x.c0, x.c1)
}
fn eq(p: &[E], index: usize) -> E {
    p.iter().enumerate().fold(E::ONE, |a, (b, &r)| {
        a * if index >> b & 1 == 0 { E::ONE + r } else { r }
    })
}
fn main_case(
    name: &str,
    fixture: impl Fn() -> Outcome<(WordProgram, Frames)>,
    bad_column: Option<usize>,
    out: &Path,
) -> Outcome<serde_json::Value> {
    let (old, frames) = fixture()?;
    let old = old.with_staged_native_bypass();
    let (key, same_frames) = fixture()?;
    assert_eq!(frames, same_frames);
    let key = key.with_fused_frontier_secondary();
    let (proof, profile) = key.prove_profiled(&frames)?;
    assert!(key.verify(&proof), "fused {name}");
    assert!(!old.verify(&proof), "cross-mode fused proof {name}");
    let old_proof = old.prove(&frames)?;
    assert!(old.verify(&old_proof));
    assert!(!key.verify(&old_proof), "cross-mode staged proof {name}");
    let mut rejected = fixtures::controls(&key, &proof) + 2;
    let mut generated_false = 0;
    if let Some(column) = bad_column {
        let mut bad = frames.clone();
        let frame = bad
            .iter_mut()
            .find_map(|component| component.first_mut())
            .ok_or("bad control needs a visit")?;
        frame[column] ^= 1;
        let bad_proof = key.prove(&bad)?;
        assert!(
            !key.verify(&bad_proof),
            "generated false fused proof {name}"
        );
        std::fs::write(out.join(format!("{name}-false.proof")), &bad_proof)?;
        rejected += 1;
        generated_false += 1;
    }
    std::fs::write(out.join(format!("{name}.proof")), &proof)?;
    eprintln!("passed {name}");
    Ok(
        json!({"name":name,"proof_bytes":proof.len(),"malformed_or_cross_mode_rejections":rejected,"generated_false_proofs":generated_false,"profile":profile}),
    )
}
fn generic_prove(n: usize, corruption: u8, zero_coefficient: bool) -> Outcome<Vec<u8>> {
    let (registry, components, counts, frames, points) = long::setup(n);
    let layout = WordLayout::compile(&registry, &components, &counts)?;
    let mut words = layout.pack_primary(&frames)?;
    if words.is_empty() {
        words.push(0)
    }
    let dense = layout.materialize(&frames)?;
    let mut session = WordProverSession::new(DOMAIN, context(n, zero_coefficient), &words)?;
    let (target, terms) = if zero_coefficient {
        (E::ZERO, vec![])
    } else {
        let ports = [
            frames[0].iter().map(|r| r[0]).collect::<Vec<_>>(),
            frames[0].iter().map(|r| r[1]).collect::<Vec<_>>(),
        ];
        let mut raw = std::array::from_fn::<_, 3, _>(|i| {
            bit_bridge::slice_claims(&ports[usize::from(i == 1)], &points[i]).unwrap()
        });
        let mut point_value: E = ports[0]
            .iter()
            .enumerate()
            .map(|(i, &v)| eq(&points[3], i) * K(v))
            .sum();
        if corruption == 1 {
            raw[0][0] += E::ONE
        }
        if corruption == 2 {
            point_value += E::ONE
        }
        if corruption == 3 {
            point_value += E::new(0, 1)
        }
        let t = session.transcript_mut();
        for slices in &raw {
            t.add_scalars(&slices.map(native))
        }
        t.add_scalar(native(point_value));
        t.grind(leanvm_verifier::BATCH_GRINDING_BITS);
        let map = RingMap::from_challenges(std::array::from_fn(|_| {
            let x = t.sample();
            E::new(x.c0, x.c1)
        }));
        let batches = std::array::from_fn(|_| {
            let x = t.sample();
            E::new(x.c0, x.c1)
        });
        long::target_and_terms(n, &points, &raw, point_value, &map, batches)
    };
    let (point, _) = staged::prove_fused_secondary(
        &layout,
        &frames,
        words,
        dense,
        &terms,
        target,
        NativeEvaluations {
            terms: &[],
            target: E::ZERO,
        },
        session.transcript_mut(),
    )?;
    Ok(session.finish_point_profiled(&point.point, point.value)?.0)
}
fn generic_verify(n: usize, proof: &[u8], zero_coefficient: bool) -> bool {
    fn checked(n: usize, proof: &[u8], zero_coefficient: bool) -> Option<()> {
        let (registry, components, counts, _, points) = long::setup(n);
        let layout = WordLayout::compile(&registry, &components, &counts).ok()?;
        let mut session =
            WordVerifierSession::new(DOMAIN, context(n, zero_coefficient), (2 * n).max(1), proof)?;
        let (target, terms) = if zero_coefficient {
            (E::ZERO, vec![])
        } else {
            let t = session.transcript_mut();
            let mut raw = [[E::ZERO; 64]; 3];
            for slices in &mut raw {
                slices.copy_from_slice(&t.next_scalars(64).ok()?)
            }
            let point_value = t.next_scalar().ok()?;
            t.grind_check(leanvm_verifier::BATCH_GRINDING_BITS).ok()?;
            let map = RingMap::from_challenges(t.samples(16).try_into().ok()?);
            let batches = t.samples(4).try_into().ok()?;
            long::target_and_terms(n, &points, &raw, point_value, &map, batches)
        };
        let point = staged::read_fused_secondary(
            &layout,
            &terms,
            target,
            NativeEvaluations {
                terms: &[],
                target: E::ZERO,
            },
            session.transcript_mut(),
        )
        .ok()?;
        session
            .finish_point(&point.point, point.value)
            .then_some(())
    }
    checked(n, proof, zero_coefficient).is_some()
}
fn zero_terminal_control(out: &Path) -> Outcome<serde_json::Value> {
    let n = 3;
    let proof = generic_prove(n, 0, true)?;
    assert!(generic_verify(n, &proof, true));
    // No local statements: Q is identically zero on and off the cube. Each
    // full quadratic is zero. Locate the terminal Y scalar by an exact replay
    // of the commitment and its three canonical visit/row rounds.
    let mut session =
        WordVerifierSession::new(DOMAIN, context(n, true), 2 * n, &proof).ok_or("zero replay")?;
    let t = session.transcript_mut();
    for _ in 0..3 {
        let polynomial = t.sumcheck_round_poly(3, E::ZERO, None)?;
        assert!(polynomial.iter().all(|&x| x == E::ZERO));
        let _ = t.sample();
    }
    let scalar_index = t.scalars_read();
    let image = t.next_scalar()?;
    assert_ne!(image, E::ZERO, "use a nontrivial image scalar");
    let mut bad = proof.clone();
    bad[16 * scalar_index] ^= 1;
    // Q(z) * changed_Y remains zero. Rejection must come from the mandatory
    // image/M/T1/PCS suffix rather than the fused product's terminal equation.
    assert!(!generic_verify(n, &bad, true));
    std::fs::write(out.join("zero-coefficient.proof"), &proof)?;
    std::fs::write(out.join("zero-coefficient-terminal-corrupt.proof"), &bad)?;
    Ok(
        json!({"scalar_index":scalar_index,"canonical_quadratic_rounds":3,"coefficient_identically_zero":true,"terminal_image_corruption_rejected":true}),
    )
}
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("fresh output required".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(parallel::num_threads(), 4);
    assert_eq!(rayon::current_num_threads(), 4);
    let mut cases = vec![];
    for n in [0, 1, 3, 65] {
        cases.push(main_case(
            &format!("native-affine-{n}"),
            || fixtures::wide(n),
            (n != 0).then_some(2),
            &out,
        )?);
    }
    for n in [3, 65] {
        cases.push(main_case(
            &format!("shared-add-and-{n}"),
            || fixtures::reused_sources(n),
            Some(2),
            &out,
        )?);
    }
    cases.push(main_case(
        "shared-add-false",
        || fixtures::reused_sources(3),
        Some(3),
        &out,
    )?);
    for (n, m) in [(0, 0), (1, 0), (3, 3), (3, 2), (65, 64)] {
        cases.push(main_case(
            &format!("paired-bus-{n}-{m}"),
            || fixtures::bus(n, m),
            (n != 0).then_some(1),
            &out,
        )?);
    }
    for (composition, layout, n) in [
        ("equal", "few_big", 3),
        ("equal", "many_tiny", 65),
        ("field_dominant", "many_tiny", 129),
    ] {
        cases.push(main_case(
            &format!("canonical-{composition}-{layout}-{n}"),
            || {
                let fixture = fixtures::canonical::Fixture::with_layout(n, composition, layout)?;
                let frames = fixture.frames(137);
                Ok((fixture.program, frames))
            },
            Some(2),
            &out,
        )?);
    }
    for (n, bus) in [(1, false), (3, true)] {
        cases.push(main_case(
            &format!("keccak-{n}-{bus}"),
            || keccak_cases::fixture(n, "bypass", bus),
            Some(25),
            &out,
        )?);
    }
    let mut generic = vec![];
    for n in [0, 1, 3, 63, 64, 65, 127, 129] {
        let proof = generic_prove(n, 0, false)?;
        assert!(generic_verify(n, &proof, false), "long selector {n}");
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!generic_verify(n, &trailing, false));
        let mut actual = 0;
        let mut producer_rejections = 0;
        for corruption in [1, 2, 3] {
            match generic_prove(n, corruption, false) {
                Ok(bad) => {
                    assert!(
                        !generic_verify(n, &bad, false),
                        "false long scalar {n}/{corruption}"
                    );
                    actual += 1;
                    std::fs::write(out.join(format!("long-{n}-false-{corruption}.proof")), bad)?;
                }
                Err(_) if n == 0 => producer_rejections += 1,
                Err(e) => return Err(e),
            }
        }
        std::fs::write(out.join(format!("long-{n}.proof")), &proof)?;
        generic.push(json!({"count":n,"generated_false_proofs":actual,"empty_nonzero_target_producer_rejections":producer_rejections,"trailing_rejection":true}));
        eprintln!("passed long {n}");
    }
    let zero = zero_terminal_control(&out)?;
    let report = json!({"scope":"complete fused keyed WordProgram proofs and generic long-selector transport; no timing/default-mode claim","cases":cases,"long_selector_transport":generic,"zero_coefficient_terminal_control":zero,"native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!(
        "{}",
        json!({"complete_program_cases":cases.len(),"long_selector_cases":generic.len(),"zero_terminal_control":true})
    );
    Ok(())
}
