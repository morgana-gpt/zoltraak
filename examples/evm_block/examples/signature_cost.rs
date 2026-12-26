//! Attribute live Mul256 calls to secp256k1 recovery in a WG1 replay.
//! Supply the program stats and counts from a verified block. This diagnostic
//! checks the counts and call records but does not itself verify the proof.
use evm_block::{Input, decode_witness};
use serde::Deserialize;
use std::fs;

const RECOVER: &str = "evm::precompile::signature::recover";
const MUL: &str = "rcs::dsl::build::custom::mul256";
const PARENTS: [&str; 3] = [
    "evm::transaction::envelope::decode",
    "evm::transaction::authorization::apply_one",
    "evm::precompile::signature::ecrecover",
];

#[derive(Deserialize)]
struct Stats {
    components: Vec<Component>,
}

#[derive(Deserialize)]
struct Component {
    name: String,
}

#[derive(Deserialize)]
struct Counts {
    counts: Vec<usize>,
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [stats, block, preimages, proof] = args.as_slice() else {
        panic!("expected STATS.json BLOCK.rlp WITNESS.json PROOF.json")
    };
    let stats: Stats = serde_json::from_slice(&fs::read(stats).unwrap()).unwrap();
    let proof: Counts = serde_json::from_slice(&fs::read(proof).unwrap()).unwrap();
    let witness = decode_witness(&fs::read(preimages).unwrap()).unwrap();
    let input = Input::from_rlp(&fs::read(block).unwrap(), witness).unwrap();
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(move || measure(input, stats, proof))
        .unwrap()
        .join()
        .unwrap();
}

fn measure(input: Input, stats: Stats, proof: Counts) {
    let (mut state, args) = input.seed().unwrap();
    let (rows, []) = witness::wg1(&mut state, &args);
    drop(state);
    let mut observed = vec![0; stats.components.len()];
    for row in &rows {
        observed[row.component] += 1;
    }
    assert!(
        observed == proof.counts,
        "component counts differ from the verified replay"
    );
    let name = |row: &witness::Instance| stats.components[row.component].name.as_str();
    let id = witness::COMPONENT_IDS
        .iter()
        .find(|(n, _)| *n == RECOVER)
        .unwrap()
        .1;
    let total = rows.iter().filter(|r| name(r) == MUL).count();
    // A synchronous call emits its own WG1 record last. Recover the exact
    // subtree by rerunning it and matching all inputs and advice. Counting
    // every call to the shared short-curve components also counts BN254.
    let mut end = 0;
    let mut calls = [0usize; 3];
    let mut muls = [0usize; 3];
    let mut pending = None;
    for (i, row) in rows.iter().enumerate() {
        if name(row) == RECOVER {
            assert!(pending.is_none(), "ambiguous recovery parent");
            // One success flag, three address limbs and the updated clock.
            let (subtree, _) = witness::wg1_at::<5>(&mut Default::default(), id, row.inputs());
            let first = (i + 1).checked_sub(subtree.len()).unwrap();
            assert!(
                !subtree.is_empty() && first >= end && rows[first..=i] == subtree,
                "recovery transcript mismatch"
            );
            pending = Some(subtree.iter().filter(|r| name(r) == MUL).count());
            end = i + 1;
        }
        // The three immediate callers finish before the next recovery.
        // Invalid precompile inputs can return without a recovery at all.
        if pending.is_some()
            && let Some(k) = PARENTS.iter().position(|&p| p == name(row))
        {
            calls[k] += 1;
            muls[k] += pending.take().unwrap();
        }
    }
    assert!(pending.is_none());
    let signatures = muls.iter().sum::<usize>();
    println!("source,recoveries,mul256,total_mul256,percent");
    let report = |source: &str, calls: usize, count: usize| {
        let percent = 100.0 * count as f64 / total.max(1) as f64;
        println!("{source},{calls},{count},{total},{percent:.5}");
    };
    for (i, source) in ["transaction", "authorization", "ecrecover"]
        .iter()
        .enumerate()
    {
        report(source, calls[i], muls[i]);
    }
    report("all_secp256k1", calls.iter().sum(), signatures);
}
