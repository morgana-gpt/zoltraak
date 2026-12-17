//! Prove/verify a small batch of independently claimed full integer products.
//! Claims are public at both call endpoints; no host product oracle admits them.
use rcs::{
    Statement, Verifier,
    description::{Component, Layer, Relation, WordSource},
    verifier::{Profile, pack_frames},
};
use serde::Deserialize;
use serde_json::json;
use std::{path::PathBuf, time::Instant};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Product {
    a: [u64; 4],
    b: [u64; 4],
    c: [u64; 4],
    d: [u64; 4],
}
impl Product {
    fn words(&self) -> Vec<u64> {
        [self.a, self.b, self.c, self.d].concat()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(args.len() == 2 || args.len() == 3 && (args[2] == "--keccak" || args[0] == "arithmetic")) {
        return Err(
            "usage: mul256-proof CLAIMS.json OUTPUT_DIRECTORY [--keccak] | verify OUTPUT_DIRECTORY | runtime CLAIMS.json | codegen OUTPUT.rs | arithmetic PROBES.json OUTPUT_DIRECTORY"
                .into(),
        );
    }
    if args[0] == "arithmetic" {
        return arithmetic(&args[1], &args[2]);
    }
    if args[0] == "codegen" {
        let mut builder = rcs::dsl::Builder::new(8);
        let arguments: Vec<_> = (0..8).map(|index| builder.input(index)).collect();
        let outputs = builder.call(rcs::dsl::Word::constant(1), &arguments, 8);
        let model = rcs::dsl::Program::compile_with_natives(
            0,
            vec![builder.finish(&outputs)],
            vec![rcs::programs::mul256::definition()],
        )?;
        std::fs::write(
            &args[1],
            model.rust_witness(0, &["native_product_caller", "native_product"])?,
        )?;
        return Ok(());
    }
    if args[0] == "runtime" {
        let products: Vec<Product> = serde_json::from_slice(&std::fs::read(&args[1])?)?;
        let mut builder = rcs::dsl::Builder::new(8);
        let arguments: Vec<_> = (0..8).map(|index| builder.input(index)).collect();
        let outputs = builder.call(rcs::dsl::Word::constant(1), &arguments, 8);
        let model = rcs::dsl::Program::compile_with_natives(
            0,
            vec![builder.finish(&outputs)],
            vec![rcs::programs::mul256::definition()],
        )?;
        for product in &products {
            let inputs = [product.a, product.b].concat();
            let execution = model.run(0, &inputs, |_, _, _, _| unreachable!())?;
            if execution.outputs != [product.c, product.d].concat() {
                return Err("native witness outputs disagree with independent claim".into());
            }
            rcs::programs::evm::validate::local_frames(&model.source, &execution.frames)?;
        }
        println!(
            "{}",
            json!({"accepted":true,"products":products.len(),"inputs":8,"outputs":8,"native_frame_words":16})
        );
        return Ok(());
    }
    if args[0] == "verify" {
        let directory = PathBuf::from(&args[1]);
        let source =
            rcs::Program::from_json(&std::fs::read_to_string(directory.join("program.json"))?)?;
        let statement: Statement =
            serde_json::from_slice(&std::fs::read(directory.join("statement.json"))?)?;
        let header: rcs::verifier::Header =
            serde_json::from_slice(&std::fs::read(directory.join("header.json"))?)?;
        let proof = std::fs::read(directory.join("proof.bin"))?;
        let key = Verifier::new(rcs::verifier::Program::from_rcs(
            &source,
            Profile::default(),
        )?);
        if !key.verify(&statement, &header, &proof) {
            return Err("native multiplication proof rejected".into());
        }
        println!(
            "{}",
            json!({"accepted":true,"products":source.components.iter().zip(&statement.counts).filter(|(c,_)|matches!(c.relation,Relation::Mul256)).map(|(_,n)|*n).sum::<u32>(),"proof_bytes":proof.len()})
        );
        return Ok(());
    }
    let products: Vec<Product> = serde_json::from_slice(&std::fs::read(&args[0])?)?;
    if products.is_empty() || products.len() > 64 {
        return Err("public probe requires 1..64 products".into());
    }
    let with_keccak = args.len() == 3;
    let mut words: Vec<_> = products.iter().flat_map(Product::words).collect();
    let port = |id, slice: std::ops::Range<usize>| {
        [WordSource::Constant(0), WordSource::Constant(id)]
            .into_iter()
            .chain(slice.map(|index| WordSource::Witness(index as u32)))
            .collect()
    };
    let mut calls: Vec<_> = (0..products.len())
        .map(|index| port(1, 16 * index..16 * index + 16))
        .collect();
    let mut components = vec![rcs::programs::mul256::callable(1)];
    let mut native_frames = vec![products.iter().map(Product::words).collect()];
    let mut counts = vec![1, products.len() as u32];
    if with_keccak {
        // The distinguished Keccak-f CPU function constructs its midpoint;
        // its actual relation and shared opening still authenticate the call.
        let model = rcs::dsl::Program::compile_with_natives(
            0,
            vec![],
            vec![rcs::programs::evm::hash::permutation()],
        )?;
        let execution = model.run(0, &[0; 25], |_, _, _, _| unreachable!())?;
        let start = words.len();
        words.extend([0; 25]);
        words.extend(execution.outputs);
        calls.push(port(2, start..start + 50));
        components.push(rcs::programs::keccak::callable_permutation(2));
        native_frames.push(execution.frames.into_iter().next().unwrap());
        counts.push(1);
    }
    components.insert(
        0,
        Component {
            subcircuits: vec![],
            witness_words: words.len() as u32,
            relation: Relation::R1cs {
                constraints: Layer::default(),
            },
            left: calls,
            right: vec![port(0, 0..words.len())],
        },
    );
    let source = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components,
    };
    source.validate()?;
    let mut frames = vec![vec![words.clone()]];
    frames.extend(native_frames);
    let statement = Statement {
        counts,
        public_input: words,
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    };
    write_proof(
        source,
        frames,
        statement,
        &args[1],
        json!({"products":products.len(),"keccak_permutations":usize::from(with_keccak),
        "native_relation":"a*b=c+2^256*d; four u64 low-limb-first words per integer"}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArithmeticProbe {
    component: String,
    arguments: Vec<u64>,
    expected: Vec<u64>,
}

fn arithmetic(input: &str, output: &str) -> Result<(), Box<dyn std::error::Error>> {
    let probes: Vec<ArithmeticProbe> = serde_json::from_slice(&std::fs::read(input)?)?;
    if probes.is_empty() || probes.len() > 64 {
        return Err("arithmetic correctness probe requires 1..64 public calls".into());
    }
    let (model, names) = rcs::programs::evm::circuit::compile("[]", 0)?;
    let mut frames = vec![vec![]; names.len()];
    let mut public = vec![];
    let mut sends = vec![];
    for probe in &probes {
        let id = names
            .iter()
            .position(|name| name == &probe.component)
            .ok_or("unknown arithmetic probe component")?;
        let execution = model.run(id as u32, &probe.arguments, |_, site, context, count| {
            rcs::programs::evm::integers::witness_advice(site, context, count)
        })?;
        // Public expected results are independent of this witness recipe.
        // Wrong results must fail the committed permutation argument.
        let start = public.len();
        public.extend(&probe.arguments);
        public.extend(&probe.expected);
        sends.push(
            std::iter::once(WordSource::Constant(0))
                .chain(std::iter::once(WordSource::Constant(id as u64)))
                .chain((start..public.len()).map(|i| WordSource::Witness(i as u32)))
                .collect(),
        );
        for (all, next) in frames.iter_mut().zip(execution.frames) {
            all.extend(next);
        }
    }
    rcs::programs::evm::validate::local_frames(&model.source, &frames)?;
    let mut source = model.source.clone();
    // Correctness probes preserve every active matrix and physical ID.
    // Empty, unvisited Boolean components are omitted from the proof key;
    // this is not a whole-library performance benchmark.
    for (component, visits) in source.components.iter_mut().zip(&frames) {
        if visits.is_empty() && !matches!(component.relation, Relation::Mul256 | Relation::Keccak) {
            *component = Component {
                subcircuits: vec![],
                witness_words: 1,
                relation: Relation::R1cs {
                    constraints: Layer::default(),
                },
                left: vec![],
                right: vec![],
            };
        }
    }
    let entry = source.components.len();
    source.entry = entry as u32;
    source.components.push(Component {
        subcircuits: vec![],
        witness_words: public.len() as u32,
        relation: Relation::R1cs {
            constraints: Layer::default(),
        },
        left: sends,
        right: vec![
            std::iter::once(WordSource::Constant(0))
                .chain(std::iter::once(WordSource::Constant(entry as u64)))
                .chain((0..public.len()).map(|i| WordSource::Witness(i as u32)))
                .collect(),
        ],
    });
    frames.push(vec![public.clone()]);
    source.validate()?;
    let statement = Statement {
        counts: frames.iter().map(|f| f.len() as u32).collect(),
        public_input: public,
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    };
    let products = source
        .components
        .iter()
        .zip(&statement.counts)
        .filter(|(c, _)| matches!(c.relation, Relation::Mul256))
        .map(|(_, n)| *n)
        .sum::<u32>();
    write_proof(
        source,
        frames,
        statement,
        output,
        json!({"public_calls":probes.len(),"products":products,"kind":"active-matrix correctness probe"}),
    )
}

fn write_proof(
    source: rcs::Program,
    frames: Vec<Vec<Vec<u64>>>,
    statement: Statement,
    output: &str,
    mut report: serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let compiled = rcs::verifier::Program::from_rcs(&source, Profile::default())?;
    let key = Verifier::new(compiled);
    let (header, packed) = pack_frames(key.program(), &frames, vec![])?;
    let packed_words = packed.len();
    let start = Instant::now();
    let proof = key.prove_owned(&statement, &header, packed)?;
    let prove_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    let accepted = key.verify(&statement, &header, &proof);
    let verify_ms = start.elapsed().as_secs_f64() * 1000.;
    if !accepted {
        return Err("committed arithmetic proof rejected".into());
    }
    let output = PathBuf::from(output);
    std::fs::create_dir_all(&output)?;
    std::fs::write(output.join("program.json"), source.to_json()?)?;
    std::fs::write(
        output.join("statement.json"),
        serde_json::to_vec_pretty(&statement)?,
    )?;
    std::fs::write(
        output.join("header.json"),
        serde_json::to_vec_pretty(&header)?,
    )?;
    std::fs::write(output.join("proof.bin"), &proof)?;
    std::fs::write(output.join("frames.json"), serde_json::to_vec(&frames)?)?;
    report["accepted"] = json!(accepted);
    report["source_components"] = json!(source.components.len());
    report["packed_words"] = json!(packed_words);
    report["proof_bytes"] = json!(proof.len());
    report["prove_ms"] = json!(prove_ms);
    report["verify_ms"] = json!(verify_ms);
    let report = serde_json::to_string_pretty(&report)?;
    std::fs::write(output.join("report.json"), &report)?;
    println!("{report}");
    Ok(())
}
