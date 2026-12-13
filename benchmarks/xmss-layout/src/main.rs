//! Test only the prover-chosen representation J,W of the unchanged XMSS program.
//! Never remove a call, change a relation or reuse a value without checking it.
#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;
#[path = "../../r1cs-comparison/src/fixture.rs"]
mod fixture;
#[path = "../../../examples/support/profile.rs"]
mod profile;
use rcs::{
    programs::xmss::XmssProgram,
    verifier::{Header, Tile, View, pack_frames},
};
use serde_json::json;
use std::time::Instant;
const S: usize = 17;
const F: usize = 18;
const K: usize = 19;
const INPUT: usize = 32;
const OUTPUT: usize = 64;
type Frames = Vec<Vec<Vec<u64>>>;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn blocks(n: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..32)
        .rev()
        .filter(move |&b| (n >> b) & 1 != 0)
        .map(move |b| (b, (n >> (b + 1)) << (b + 1)))
}
// At each layer the XMSS solver puts eight full calls first and 85 short calls next.
// A single block of a given length exists per component. Prefer short over full.
fn align(f: &mut Frames) -> [usize; 32] {
    let rows = std::mem::take(&mut f[K]);
    let (ns, nf) = (f[S].len(), f[F].len());
    let total = ns + nf;
    assert_eq!(total, rows.len());
    let mut pool = [Vec::with_capacity(ns), Vec::with_capacity(nf)];
    for (i, row) in rows.into_iter().enumerate() {
        pool[usize::from(i % 93 < 8)].push(Some(row));
    }
    let mut jobs = [0; 32];
    let mut out: Vec<Option<Vec<u64>>> = (0..total).map(|_| None).collect();
    for (b, y) in blocks(total) {
        for (j, num) in [ns, nf].into_iter().enumerate() {
            if num & (1 << b) == 0 {
                continue;
            }
            let start = (num >> (b + 1)) << (b + 1);
            jobs[b] = S + j;
            for i in 0..1 << b {
                out[y + i] = pool[j][start + i].take();
            }
            break;
        }
    }
    let mut spare = pool.into_iter().flatten().flatten();
    f[K] = out
        .into_iter()
        .map(|x| x.unwrap_or_else(|| spare.next().unwrap()))
        .collect();
    assert!(spare.next().is_none());
    jobs
}
fn len(t: &Tile) -> usize {
    1 << (t.local.free_bits + t.instance_bits - 6)
}
fn src(t: &Tile) -> usize {
    t.source_offset as usize / 64
}
fn col(t: &Tile) -> usize {
    t.local.offset as usize / 64
}
fn shrink(h: &mut Header, w: &mut Vec<u64>, jobs: &[usize; 32]) -> (usize, usize) {
    let mut keep = vec![];
    let mut share = vec![];
    let mut zero = 0;
    let full = w.len();
    for t in &h.tiles {
        assert!(t.view == View::Bit && t.local.free_bits >= 6);
        let b = t.instance_bits as usize;
        let n = 1 << b;
        let peer = jobs[b];
        if t.component as usize != K || peer == 0 || col(t) < INPUT {
            keep.push(*t);
            continue;
        }
        for i in 0..len(t) / n {
            let x = col(t) + i;
            let mut lane = *t;
            lane.local.offset = (x * 64) as u64;
            lane.local.free_bits = 6;
            lane.source_offset = ((src(t) + i * n) * 64) as u64;
            let v = &w[src(&lane)..src(&lane) + n];
            let dest = if x >= OUTPUT {
                Some(if peer == S { 9 } else { 45 } + (x - OUTPUT))
            } else if peer == S {
                match x - INPUT {
                    3 | 11..=15 | 17..=24 => {
                        assert!(v.iter().all(|a| *a == 0));
                        zero += n;
                        continue;
                    }
                    j @ 0..=1 => Some(j),
                    j @ (4 | 5 | 7 | 8 | 9) => Some(j - 1),
                    _ => None,
                }
            } else if x - INPUT >= 17 {
                Some(3 + x - INPUT)
            } else {
                None
            };
            if let Some(dst) = dest {
                share.push((lane, peer, dst));
            } else {
                keep.push(lane);
            }
        }
    }
    keep.sort_by_key(|t| std::cmp::Reverse(len(t)));
    let live: usize = keep.iter().map(len).sum();
    let mut new = Vec::with_capacity(live);
    let mut aliases = vec![];
    for (mut lane, peer, dst) in share {
        let n = len(&lane);
        let mut pos = 0;
        let p = keep
            .iter()
            .find(|p| {
                let found = p.component as usize == peer
                    && p.instance_bits == lane.instance_bits
                    && col(p) <= dst
                    && dst < col(p) + len(p) / n;
                if !found {
                    pos += len(p);
                }
                found
            })
            .unwrap();
        let off = n * (dst - col(p));
        assert_eq!(
            &w[src(&lane)..src(&lane) + n],
            &w[src(p) + off..src(p) + off + n]
        );
        lane.source_offset = ((pos + off) * 64) as u64;
        aliases.push(lane);
    }
    for t in &mut keep {
        let old = src(t);
        assert_eq!(new.len() % len(t), 0);
        t.source_offset = (new.len() * 64) as u64;
        new.extend_from_slice(&w[old..old + len(t)]);
    }
    keep.extend(aliases);
    h.tiles = keep;
    h.word_bits = live.next_power_of_two().ilog2() as u8;
    *w = new;
    (full - live - zero, zero)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let n = args[1].parse::<usize>()?;
    let threads = args[2].parse::<usize>()?;
    let reps = args[3].parse::<usize>()?;
    parallel::set_num_threads(threads);
    parallel::init();
    let model = XmssProgram::new()?;
    let key = &model.verifier;
    let mut results = Vec::new();
    for r in 0..=reps {
        let (claims, sigs): (Vec<_>, Vec<_>) = fixture::batch_from(r * n, n).into_iter().unzip();
        let mut expected = None;
        for order in 0..3 {
            let control = if args.get(4).is_some_and(|x| x == "domain") {
                "wide"
            } else {
                "order"
            };
            let mode = ["base", control, "share"][(order + r) % 3];
            let start = Instant::now();
            let (s, mut f) = model.solve_frames(&claims, &sigs)?;
            let solve = ms(start);
            assert_eq!(s.log_inv_rate, 1);
            assert_eq!(
                (f[S].len(), f[F].len(), f[K].len()),
                (170 * n, 16 * n, 186 * n)
            );
            if let Some(ref st) = expected {
                assert_eq!(&s, st);
            } else {
                expected = Some(s.clone());
            }
            let start = Instant::now();
            let jobs = if mode != "base" {
                align(&mut f)
            } else {
                [0; 32]
            };
            let (mut header, mut words) = pack_frames(key.program(), &f, vec![])?;
            let plain = words.len();
            assert_eq!(plain, 25769 * n + 5);
            let (alias, zero) = if matches!(mode, "share" | "wide") {
                shrink(&mut header, &mut words, &jobs)
            } else {
                (0, 0)
            };
            if mode == "wide" {
                header.word_bits = plain.next_power_of_two().ilog2() as u8;
            }
            let pack = ms(start);
            let count = words.len();
            let stack = header.word_bits as usize;
            let cfg = leanvm_verifier::derive_config(stack, 1)?;
            let lane = 1usize << (stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
            drop(f);
            let prof = profile::Profile::default();
            let guard = tracing::subscriber::set_default(prof.clone());
            let start = Instant::now();
            let proof = key.prove_owned(&s, &header, words)?;
            let prove = ms(start);
            drop(guard);
            let start = Instant::now();
            key.verify(&s, &header, &proof)?;
            let verify = ms(start);
            let row = json!({"run":r,"mode":mode,"order":order,"n":n,"threads":threads,"verified":true,
              "solve":solve,"pack":pack,"prove":prove,"sum":solve+pack+prove,"verify":verify,
              "live_words":count,"committed_words":count.next_multiple_of(lane),"tiles":header.tiles.len(),
              "header_bincode":bincode::serialized_size(&header)?,"proof_bytes":proof.to_bytes().len(),
              "aliased":alias,"zero":zero,"stack":stack,"queries":cfg.queries,"rates":cfg.log_inv_rates,
              "profile":prof.report()});
            eprintln!(
                "n {n} run {r} {mode} words {count} pack {pack:.2} prove {prove:.2} verify {verify:.2}"
            );
            results.push(row);
        }
    }
    println!(
        "{}",
        json!({"program":format!("{:?}",key.program_id()),"runs":results})
    );
    Ok(())
}
