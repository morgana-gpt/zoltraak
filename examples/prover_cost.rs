//! Verified standalone inputs for the seven-factor block cost fit.
//! Build WG2 images before timing so the interval matches Block prover.
//! Pass --reuse first to warm up once per case and retain Mul256 scratch.
//! The default includes allocation and release of the workspace per proof.
use rcs::{
    Component, Program, Statement, Verifier,
    description::{AffineBit, FieldAffine, Layer, Relation, WordSource},
    verifier::{self, Wg2, pack_wg2},
};
use std::time::Instant;
use zoltraak_witness_runtime::allocation::{ComponentRange, Images, Layout};

// The two stress cases use the same program, counts and packed layouts.
// Each group rotates the wires of the same three words by one more bit.
fn fill_dense(images: &mut Images<Box<[u64]>>) {
    let mut state = 0x6a09_e667_f3bc_c909u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for (i, frame) in images.witness.chunks_exact_mut(3).enumerate() {
        let (a, b) = (next(), next());
        frame.copy_from_slice(&[a, b, a & b]);
        for (words, &value) in images.boolean.iter_mut().zip(frame.iter()) {
            for (g, word) in words[i * 64..][..64].iter_mut().enumerate() {
                *word = value.rotate_right(g as u32);
            }
        }
        for tuples in &mut images.permutation {
            tuples[i] = a;
        }
    }
}

fn run(kind: &str, n: usize, trials: usize, reuse: bool) {
    // The ordinary frame uses all-one words (field inputs use the value 1).
    // Both sides carry identical tuples. Custom calls add a single send
    // per instance, matched by the custom component's fixed receive port.
    let (width, slots, tuple_words, bits, fields) = match kind {
        "narrow" => (1, 8, 1, 64, 0),
        "wide" => (1, 2, 32, 64, 0),
        "uniform" | "dense" => (3, 1, 1, 4096, 0),
        "boolean" => (1, 1, 1, 4096, 0),
        "witness" => (64, 1, 1, 64, 0),
        "field" => (1, 1, 1, 0, 64),
        "mul" | "keccak" => (1, 0, 0, 64, 0),
        _ => panic!("unknown case"),
    };
    let relation = if fields > 0 {
        let x = FieldAffine {
            constant: [0, 0],
            terms: vec![(0, [1, 0])],
        };
        Relation::FieldR1cs {
            rows: vec![[x.clone(), x.clone(), x]; fields],
        }
    } else {
        let lanes = |input: usize| {
            (0..bits)
                .map(|i| {
                    let bit = if matches!(kind, "uniform" | "dense") {
                        input * 64 + (i + i / 64) % 64
                    } else {
                        i % 64
                    };
                    AffineBit::wire(bit as u32)
                })
                .collect()
        };
        Relation::R1cs {
            constraints: Layer {
                left: lanes(0),
                right: lanes(1),
                add: lanes(2),
            },
        }
    };
    let tuples = vec![vec![WordSource::Witness(0); tuple_words]; slots];
    let mut caller = Component {
        witness_words: width as u32,
        relation,
        left: tuples.clone(),
        right: tuples,
    };
    let value = if fields > 0 { 1 } else { u64::MAX };
    let mut left = vec![value; slots * tuple_words];
    let right = left.clone();
    let mut widths = [vec![64 * tuple_words; slots], vec![64 * tuple_words; slots]];
    let mut child = None;
    let mut frame = Vec::new();
    let mut committed = width * 64;
    if kind == "mul" {
        child = Some(rcs::programs::mul256::callable(1));
        frame = vec![0; 16];
        frame[0] = 17;
        frame[4] = 23;
        frame[8] = 17 * 23;
        committed += 1024;
    } else if kind == "keccak" {
        child = Some(rcs::programs::keccak::callable_permutation(1));
        let mut output = [0; 25];
        keccak256::keccak_f(&mut output);
        frame = [output, [0; 25]].concat();
        committed += 4800;
    }
    if let Some(c) = &child {
        let send: Vec<_> = c.right[0]
            .iter()
            .map(|word| word.evaluate(&frame))
            .collect();
        widths[0].push(send.len() * 64);
        left.extend_from_slice(&send);
        caller
            .left
            .push(send.into_iter().map(WordSource::Constant).collect());
    }
    let custom = usize::from(child.is_some());
    let source = Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: std::iter::once(caller).chain(child).collect(),
    };
    let program = verifier::Program::from_rcs(&source, Default::default()).unwrap();
    let key = Verifier::naive(program).unwrap();
    let stride = Layout {
        witness: width,
        boolean: bits / 64,
        field: fields * 2,
        permutation: [left.len(), right.len()],
    };
    let mut ranges = vec![ComponentRange {
        count: n,
        base: Layout::ZERO,
        stride,
    }];
    let mut tuple_bits = vec![[widths[0].as_slice(), widths[1].as_slice()]];
    let mut witness = vec![value; width * n];
    if custom != 0 {
        ranges.push(ComponentRange {
            count: n,
            base: Layout {
                witness: witness.len(),
                ..Layout::ZERO
            },
            stride: Layout {
                witness: frame.len(),
                ..Layout::ZERO
            },
        });
        tuple_bits.push([&[], &[]]);
        witness.extend(frame.repeat(n));
    }
    let mut images = Images {
        witness: witness.into_boxed_slice(),
        boolean: std::array::from_fn(|_| vec![value; stride.boolean * n].into_boxed_slice()),
        field: std::array::from_fn(|_| [1, 0].repeat(fields * n).into_boxed_slice()),
        permutation: [
            left.repeat(n).into_boxed_slice(),
            right.repeat(n).into_boxed_slice(),
        ],
    };
    if kind == "dense" {
        fill_dense(&mut images);
    }
    let st = Statement {
        counts: vec![n.try_into().unwrap(); ranges.len()],
        left: vec![],
        right: vec![],
        log_inv_rate: 1,
    };
    let (header, words) = pack_wg2(key.program(), &ranges, &images.witness).unwrap();
    let wg = Wg2 {
        components: &ranges,
        images: &images,
        tuple_bits: &tuple_bits,
    };
    let mut workspace = rcs::ProverWorkspace::default();
    let mut times = Vec::new();
    for i in 0..trials + usize::from(reuse) {
        let owned = words.clone();
        let start = Instant::now();
        let proof = if reuse {
            workspace.prove_wg2(&key, &st, &header, owned, wg)
        } else {
            key.prove_wg2(&st, &header, owned, wg)
        }
        .unwrap();
        if !reuse || i != 0 {
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
        key.verify(&st, &header, &proof).unwrap();
    }
    if reuse {
        eprintln!("{kind}-{n} retained {} bytes", workspace.scratch_bytes());
    }
    times.sort_by(f64::total_cmp);
    let factors = [
        (left.len() + right.len()) * 64 + custom * left.len() * 64,
        2 * (slots + custom),
        bits,
        committed,
        fields,
        usize::from(kind == "keccak"),
        usize::from(kind == "mul"),
    ]
    .map(|x| x * n);
    println!(
        "{kind}-{n},{},{:.6}",
        factors.map(|x| x.to_string()).join(","),
        (times[trials / 2] + times[(trials - 1) / 2]) / 2.
    );
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let usage = "prover_cost [--reuse] [--stress] TRIALS COUNT...";
    let reuse = args.next_if(|arg| arg == "--reuse").is_some();
    let first = args.next().expect(usage);
    let (kinds, trials): (&[&str], usize) = if first == "--stress" {
        (
            &["uniform", "dense"],
            args.next().expect(usage).parse().unwrap(),
        )
    } else {
        (
            &[
                "narrow", "wide", "boolean", "witness", "field", "keccak", "mul",
            ],
            first.parse().unwrap(),
        )
    };
    assert!(trials > 0 && args.len() > 0);
    println!("case,permutation_bits,tuples,boolean_bits,witness_bits,field_rows,keccak,bigmul,ms");
    for n in args {
        let n: usize = n.parse().unwrap();
        assert!(n > 0);
        for &kind in kinds {
            run(kind, n, trials, reuse);
        }
    }
}
