//! Matched XMSS, copy-only, mixed and standalone measurements.
#[allow(dead_code)]
#[path = "../support/xmss_fixture.rs"]
mod fixture;
#[path = "../support/profile.rs"]
mod profile;
#[allow(dead_code)]
#[path = "../xmss/program.rs"]
mod program;

use rcs::{
    Statement, Verifier,
    description::{Relation, WordSource},
    verifier::{Header, pack_frames},
};
use serde_json::json;
use std::time::Instant;
use zoltraak_bitz::{Workspace, mul};

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

type Frames = Vec<Vec<Vec<u64>>>;
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn product(&mut self) -> [u64; 16] {
        let mut row = [0; 16];
        for x in &mut row[..8] {
            *x = self.next();
        }
        for a in 0..4 {
            let mut carry = 0;
            for b in 0..4 {
                let x = row[a] as u128 * row[4 + b] as u128 + row[8 + a + b] as u128 + carry;
                row[8 + a + b] = x as u64;
                carry = x >> 64;
            }
            row[12 + a] = carry as u64;
        }
        row
    }
}

// Randomize static call sites. Every instance of a selected component
// executes the new port. Counts of one allow exact boundary probes.
fn inject(source: &mut rcs::Program, frames: &Frames, count: usize, seed: u64) -> Vec<usize> {
    let mut sites = Random(seed);

    let id = frames.len();
    let mut remaining = count;
    let mut ports = vec![0; id];
    while remaining > 0 {
        let candidates: Vec<_> = frames
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                !source.components[*i].is_keccak()
                    && (1..=remaining).contains(&f.len())
                    && (remaining < frames[1].len() || f.len() > 1)
            })
            .map(|(i, _)| i)
            .collect();
        let c = candidates[sites.next() as usize % candidates.len()];
        ports[c] += 1;
        remaining -= frames[c].len();
        let component = &mut source.components[c];
        let first = component.witness_words;
        if let Relation::R1cs { constraints } = &component.relation {
            component.relation = Relation::MixedR1cs {
                boolean_words: first,
                constraints: constraints.clone(),
                rows: vec![Default::default()],
            };
        }
        let port = [WordSource::Constant(0), WordSource::Constant(id as u64)]
            .into_iter()
            .chain((first..first + 16).map(WordSource::Witness))
            .collect();
        component.left.push(port);
        component.witness_words += 16;
    }
    source.components.push(rcs::programs::mul256::callable(id));
    ports
}

fn populate(frames: &mut Frames, ports: &[usize], seed: u64) {
    let mut data = Random(seed);
    let mut calls = vec![];
    for (rows, &slots) in frames.iter_mut().zip(ports) {
        for _ in 0..slots {
            for row in rows.iter_mut() {
                let product = data.product();
                row.extend(product);
                calls.push(product.to_vec());
            }
        }
    }
    frames.push(calls);
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
struct Case<'a> {
    label: &'static str,
    key: &'a Verifier,
    st: Statement,
    h: Header,
    words: Vec<u64>,
}
impl Case<'_> {
    fn sample(&self, trace: bool) -> serde_json::Value {
        let profile = profile::Profile::default();
        let words = self.words.clone();
        let guard = trace.then(|| tracing::subscriber::set_default(profile.clone()));
        let start = Instant::now();
        let proof = self.key.prove_owned(&self.st, &self.h, words).unwrap();
        let prove = ms(start);
        drop(guard);
        let start = Instant::now();
        self.key.verify(&self.st, &self.h, &proof).unwrap();
        let verify = ms(start);
        json!({"case":self.label,"prove":prove,"verify":verify,"bytes":proof.len(),"spans":profile.report()})
    }

    fn blocks(&self) -> Vec<&[u64]> {
        let mut blocks = Vec::new();
        for tile in &self.h.tiles {
            if self.key.program().components[tile.component as usize].mul256 {
                let start = tile.source_offset as usize / 64;
                let n = 16usize << tile.instance_bits;
                assert_eq!(tile.local.free_bits, 4);
                assert_eq!(tile.local.offset, 0);
                blocks.push(&self.words[start..start + n]);
            }
        }
        blocks
    }

    fn standalone(&self, trace: bool) -> serde_json::Value {
        let profile = profile::Profile::default();
        let blocks = self.blocks();
        let guard = trace.then(|| tracing::subscriber::set_default(profile.clone()));
        let start = Instant::now();
        let mut ws = Workspace::default();
        let proofs: Vec<_> = blocks
            .iter()
            .enumerate()
            .map(|(i, block)| mul::prove(&mut ws, &[i as u8; 32], block).unwrap())
            .collect();
        drop(ws);
        let prove = ms(start);
        drop(guard);
        let start = Instant::now();
        for (i, ((proof, q), block)) in proofs.iter().zip(blocks).enumerate() {
            assert_eq!(q.row.len() * q.column.len(), 64 * block.len());
            assert_eq!(
                mul::verify(&[i as u8; 32], block.len().ilog2() as usize - 4, proof).as_ref(),
                Some(q)
            );
        }
        let verify = ms(start);
        let bytes: usize = proofs
            .iter()
            .map(|(p, _)| p.hints.len() + p.narg_string.len())
            .sum();
        json!({"case":"isolated","prove":prove,"verify":verify,"bytes":bytes,"spans":profile.report()})
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let n: usize = args.next().unwrap().parse().unwrap();
    let reps: usize = args.next().unwrap().parse().unwrap();
    assert!(n >= 2 && reps > 0);
    parallel::set_num_threads(1);
    parallel::init();
    assert_eq!(rayon_threads(), 1);
    let model = program::program().unwrap();
    let fixture = |pass| {
        let (claims, sigs): (Vec<_>, Vec<_>) = fixture::batch_from(pass * n, n).into_iter().unzip();
        model.solve_frames(&claims, &sigs).unwrap()
    };
    let (template, frames) = fixture(0usize);
    let seed = 0x88d23597bb2d512du64;
    let traced: usize = args.next().unwrap().parse().unwrap();
    assert!(traced > 0 && args.len() > 0);
    for arg in args {
        let count: usize = arg.parse().unwrap();
        assert!(count > 0);
        let mut source = model.program.source.clone();
        let ports = inject(&mut source, &frames, count, seed);
        let mut compiled =
            rcs::verifier::Program::from_rcs(&source, model.verifier.program().profile).unwrap();
        let mixed_key = Verifier::new(compiled.clone()).unwrap();
        // Control only. Keep every word, call and tuple map. This key
        // deliberately does not certify the product.
        compiled.components.last_mut().unwrap().mul256 = false;
        let copy_key = Verifier::new(compiled).unwrap();
        for pass in 0..=reps + traced {
            let (st, mut populated) = fixture(pass);
            assert_eq!(st.counts, template.counts);
            let k = *st.counts.last().unwrap();
            let (h, words) = pack_frames(model.verifier.program(), &populated, vec![]).unwrap();
            let base = Case {
                label: "base",
                key: &model.verifier,
                st,
                h,
                words,
            };
            populate(
                &mut populated,
                &ports,
                seed ^ 0xd3dce791ae110597 ^ pass as u64,
            );
            let mut st = base.st.clone();
            st.counts.push(count.try_into().unwrap());
            let (h, words) = pack_frames(mixed_key.program(), &populated, vec![]).unwrap();
            assert_eq!(words.len(), base.words.len() + 32 * count);
            let mixed = Case {
                label: "mixed",
                key: &mixed_key,
                st: st.clone(),
                h: h.clone(),
                words: words.clone(),
            };
            let copy = Case {
                label: "copy",
                key: &copy_key,
                st,
                h,
                words,
            };
            let blocks: Vec<_> = mixed.blocks().iter().map(|w| w.len() / 16).collect();
            assert_eq!(blocks.iter().sum::<usize>(), count);
            assert_eq!(blocks.len(), count.count_ones() as usize);
            let layout = json!({"xmss":n,"keccak":k,"products":count,"ports":ports,"counts":base.st.counts,"blocks":blocks,"seed":seed,
            "base_words":base.words.len(),"words":mixed.words.len(),"word_bits":[base.h.word_bits,mixed.h.word_bits],
            "tiles":[base.h.tiles.len(),mixed.h.tiles.len()],"tensor":[base.key.program().tensor.len(),mixed.key.program().tensor.len()]});

            let trace = pass > reps;
            for i in 0..4 {
                let sample = match (i + pass) % 4 {
                    0 => base.sample(trace),
                    1 => copy.sample(trace),
                    2 => mixed.sample(trace),
                    _ => mixed.standalone(trace),
                };
                if trace && matches!(sample["case"].as_str(), Some("mixed" | "isolated")) {
                    assert_eq!(sample["spans"]["Prove GKR"][0], blocks.len());
                }
                if pass != 0 {
                    println!(
                        "{}",
                        json!({"layout":layout,"pass":pass,"trace":trace,"sample":sample})
                    );
                }
            }
        }
    }
}
fn rayon_threads() -> usize {
    std::env::var("RAYON_NUM_THREADS")
        .expect("set RAYON_NUM_THREADS=1")
        .parse()
        .unwrap()
}
