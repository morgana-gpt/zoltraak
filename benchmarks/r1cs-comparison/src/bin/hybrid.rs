//! Measurement-only application descriptions. No changes to either proof engine.
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
#[path = "../fixture.rs"]
mod fixture;
#[path = "../../../../examples/support/profile.rs"]
mod profile;

use leanvm_verifier as whir;
use rcs::{
    Component, Program, Statement, Verifier,
    description::{Relation, WordSource::*},
    flock::Flock,
    programs::{keccak::callable_permutation, xmss::XmssProgram},
    verifier::{self, BooleanBackend, Profile, pack_frames},
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Instant};

type Frames = Vec<Vec<Vec<u64>>>;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const K: usize = 19;
const SPONGES: [usize; 2] = [17, 18];
const TAG: u64 = 1; // nonzero final word distinguishes endpoints from zero-padded 8-word XMSS claims
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn tiled(p: &Program, b: BooleanBackend) -> rcs::Result<Verifier> {
    Verifier::new(verifier::Program::from_rcs(
        p,
        Profile {
            boolean: b,
            ..Default::default()
        },
    )?)
}

// Remove only the permutation relation and its two incoming call sites.
// In the linked version, consume the same 50 lanes from a public read-once tape.
fn arithmetic(mut p: Program, linked: bool) -> Program {
    assert_eq!(p.components.pop().unwrap(), callable_permutation(K));
    assert_eq!(p.components.len(), K);
    for i in SPONGES {
        let c = &mut p.components[i];
        let mut call = c.left.pop().unwrap();
        assert_eq!(call.len(), 52);
        assert_eq!(&call[..2], &[Constant(0), Constant(K as u64)]);
        if linked {
            call[0] = Constant(2);
            call[1] = Witness(c.witness_words);
            call.push(Constant(TAG));
            c.witness_words += 1;
            c.right.push(call);
        }
    }
    assert!(
        p.components
            .iter()
            .all(|c| matches!(c.relation, Relation::R1cs { .. }))
    );
    p
}

// A one-word index, with views into the permutation's original input/output tiles.
// In the Keccak-only proof the exact same table starts at public address zero.
fn keccak_key() -> rcs::Result<Verifier> {
    let empty = Relation::R1cs {
        constraints: Default::default(),
    };
    let mut call = vec![Constant(0), Constant(2)];
    call.extend((32..57).chain(64..89).map(Witness));
    let mut read = call.clone();
    read[0] = Constant(2);
    read[1] = Witness(0);
    read.push(Constant(TAG));
    let entry = Component {
        witness_words: 1,
        relation: empty.clone(),
        left: vec![],
        right: vec![vec![Constant(0), Constant(0)]],
    };
    let caller = Component {
        witness_words: 89,
        relation: empty,
        left: vec![call],
        right: vec![read],
    };
    tiled(
        &Program {
            version: rcs::PROTOCOL_VERSION,
            entry: 0,
            components: vec![entry, caller, callable_permutation(2)],
        },
        BooleanBackend::Rmfe16,
    )
}

fn split(s: &mut Statement, f: &mut Frames, permutations: Vec<Vec<u64>>) -> (Statement, Frames) {
    let n = permutations.len();
    let base = s.read_once.len();
    let mut by_output: HashMap<&[u64], Vec<usize>> = HashMap::new();
    let mut tape = Vec::with_capacity(n);
    for (i, row) in permutations.iter().enumerate() {
        by_output.entry(&row[..25]).or_default().push(base + i);
        tape.push([&row[25..], &row[..25], &[TAG]].concat());
    }
    for id in SPONGES {
        for row in &mut f[id] {
            let index = by_output
                .get_mut(&row[row.len() - 25..])
                .unwrap()
                .pop()
                .unwrap();
            row.push(index as u64);
        }
    }
    assert!(by_output.values().all(Vec::is_empty));
    s.read_once.extend_from_slice(&tape);
    let k = Statement {
        counts: vec![1, n as u32, n as u32],
        public_input: vec![],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: tape,
        log_inv_rate: 1,
    };
    let frames = vec![
        vec![],
        (0..n).map(|i| vec![i as u64]).collect(),
        permutations,
    ];
    (k, frames)
}

fn negative_checks(
    s: &Statement,
    start: usize,
    mut verify: impl FnMut(&Statement) -> bool,
) -> Vec<&'static str> {
    let mut bad = s.clone();
    let mut tested = Vec::new();
    for (index, label) in [(0, "input"), (25, "output")] {
        bad.read_once[start][index] ^= 1;
        assert!(!verify(&bad), "tampering accepted: {label}");
        bad.read_once[start][index] ^= 1;
        tested.push(label);
    }
    bad.read_once[start + 1] = bad.read_once[start].clone();
    assert_ne!(bad.read_once[start + 1], s.read_once[start + 1]);
    assert!(!verify(&bad), "duplicate accepted");
    tested.push("duplicate");
    tested
}

fn prove_tiled(
    key: &Verifier,
    s: &Statement,
    f: &Frames,
    sidecar: bool,
    test: Option<usize>,
) -> Result<Value> {
    let start = Instant::now();
    let (mut h, words) = pack_frames(key.program(), f, vec![])?;
    if sidecar {
        for i in 0..h.tiles.len() {
            let mut tile = h.tiles[i];
            if tile.component == 2 && tile.local.offset >= 1 << 11 {
                tile.component = 1;
                h.tiles.push(tile);
            }
        }
        assert_eq!(words.len(), 76 * s.read_once.len());
    }
    let pack = ms(start);
    let trace = profile::Profile::default();
    let guard = tracing::subscriber::set_default(trace.clone());
    let start = Instant::now();
    let proof = key.prove(s, &h, &words)?;
    let prove = ms(start);
    drop(guard);
    let start = Instant::now();
    key.verify(s, &h, &proof)?;
    let verify = ms(start);
    let tests =
        test.map(|offset| negative_checks(s, offset, |x| key.verify(x, &h, &proof).is_ok()));
    let stack = usize::from(h.word_bits).max(whir::MIN_STACKED_LOG);
    let cfg = whir::derive_config(stack, 1)?;
    let lane = 1usize << (stack - whir::INITIAL_FOLDING_FACTOR);
    let mut result = r1cs_comparison::sizes(&proof, stack, &cfg);
    result.as_object_mut().unwrap().extend(json!({
        "pack_ms":pack,"prove_ms":prove,"verify_ms":verify,"verified":true,"rejected":tests,
        "profile":trace.report(),"stack":stack,"queries":cfg.queries,"folds":cfg.folds,"log_inv_rates":cfg.log_inv_rates,
        "words":words.len(),"committed_bits":64*words.len().next_multiple_of(lane),"tiles":h.tiles.len()
    }).as_object().unwrap().clone());
    Ok(result)
}

fn prove_flock(key: &Flock, s: &Statement, f: &Frames, test: Option<usize>) -> Result<Value> {
    let start = Instant::now();
    let proof = key.prove(s, f, vec![])?;
    let prove = ms(start);
    let start = Instant::now();
    key.verify(s, &proof)?;
    let verify = ms(start);
    let tests = test.map(|offset| negative_checks(s, offset, |x| key.verify(x, &proof).is_ok()));
    let pcs = &proof.commitment.params;
    use flock_core::pcs::ligerito::{LigeritoProfile, embedded_security_config};
    let toml = embedded_security_config(pcs.m, LigeritoProfile::Fast).unwrap();
    assert_eq!(
        toml,
        std::fs::read_to_string(format!("configs/m{}_fast.toml", pcs.m))?
    );
    assert_eq!((pcs.log_inv_rate, pcs.log_batch_size), (1, 6));
    let opening = bincode::serialized_size(&proof.proof.pcs_open)? as usize;
    Ok(json!({
        "pack_ms":0., "prove_ms":prove,"verify_ms":verify,"verified":true,"rejected":tests,
        "proof_bytes":proof.size(),"pcs_bytes":opening,"other_bytes":proof.size()-opening,
        "wiring_bytes":bincode::serialized_size(&proof.proof.wiring)?,"pcs":pcs,
        "committed_bits":pcs.num_lanes.unwrap_or(1<<pcs.log_batch_size)*(1usize<<(pcs.m-pcs.log_batch_size))
    }))
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let mode = &args[1];
    let n = args[2].parse::<usize>()?;
    let t = args[3].parse::<usize>()?;
    let repeats = args[4].parse::<usize>()?;
    parallel::set_num_threads(t);
    parallel::init();
    assert_eq!(parallel::num_threads(), t);
    assert_eq!(rayon::current_num_threads(), t);
    assert!(matches!(
        mode.as_str(),
        "baseline"
            | "cut-rmfe16"
            | "cut-rs64"
            | "cut-flock"
            | "public-flock"
            | "public-rmfe16"
            | "public-rs64"
    ));
    let model = XmssProgram::new()?;
    let base = mode == "baseline";
    let linked = mode.starts_with("public-");
    let use_flock = mode.ends_with("flock");
    let program = if base {
        model.program.clone()
    } else {
        arithmetic(model.program.clone(), linked)
    };
    let b = if mode.ends_with("rs64") {
        BooleanBackend::Rs64
    } else {
        BooleanBackend::Rmfe16
    };
    let fkey = use_flock.then(|| Flock::new(&program)).transpose()?;
    let tkey = (!use_flock).then(|| tiled(&program, b)).transpose()?;
    let kkey = linked.then(keccak_key).transpose()?;
    let mut runs = Vec::new();
    let row_counts: Vec<_> = program
        .components
        .iter()
        .map(|c| c.local_r1cs().map_or(0, |l| l.left.len()))
        .collect();
    for run in 0..=repeats {
        eprintln!("RUN {run}");
        let (claims, signatures): (Vec<_>, Vec<_>) =
            fixture::batch_from(run * n, n).into_iter().unzip();
        let start = Instant::now();
        let (mut s, mut f) = model.solve_frames(&claims, &signatures)?;
        let solve = ms(start);
        let calls = f[K].len();
        assert_eq!(calls, 186 * n);
        let input_hash = r1cs_comparison::digest(s.read_once.iter().flatten().copied());
        let endpoints = r1cs_comparison::digest(f[K].iter().flatten().copied());
        for row in &f[K] {
            let mut check: [u64; 25] = row[25..].try_into()?;
            keccak256::keccak_f(&mut check);
            assert_eq!(check, &row[..25]);
        }
        let start = Instant::now();
        let side = if base {
            None
        } else {
            s.counts.pop();
            let k = f.pop().unwrap();
            if linked {
                Some(split(&mut s, &mut f, k))
            } else {
                None
            }
        };
        let prep = ms(start);
        if let Some((ks, _)) = side.as_ref() {
            assert_eq!(s.read_once.len(), n + calls);
            assert_eq!(ks.read_once.len(), calls);
            assert_eq!(&s.read_once[n..], &ks.read_once);
            assert!(
                ks.read_once
                    .iter()
                    .all(|row| row.len() == 51 && row[50] == TAG)
            );
        }
        let test = (linked && run == 0).then_some(n);
        let main = if let Some(key) = fkey.as_ref() {
            prove_flock(key, &s, &f, test)?
        } else {
            prove_tiled(tkey.as_ref().unwrap(), &s, &f, false, test)?
        };
        let k = if let Some((ks, kf)) = side {
            Some(prove_tiled(
                kkey.as_ref().unwrap(),
                &ks,
                &kf,
                true,
                test.map(|_| 0),
            )?)
        } else {
            None
        };
        let rows: usize = s
            .counts
            .iter()
            .zip(&row_counts)
            .map(|(&count, rows)| count as usize * rows)
            .sum();
        runs.push(json!({"run":run,"solve_ms":solve,"prepare_ms":prep,"calls":calls,"public_bytes_extra":if linked{400*calls}else{0},
            "input_hash":input_hash,"endpoint_hash":endpoints,"main":main,"keccak":k,
            "counts":s.counts,"boolean_rows":rows}));
    }
    println!(
        "{}",
        json!({"mode":mode,"signatures":n,"threads":t,"rows_by_component":row_counts,"runs":runs})
    );
    Ok(())
}
