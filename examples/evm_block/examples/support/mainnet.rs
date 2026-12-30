//! Convert the pinned ZisK reth fixtures to the block runner's two file formats.
//! The offsets below are specific to this corpus. Check the entire file against
//! the embedded manifest before reading any variable-length fields.
#[allow(dead_code)]
#[path = "../../../common/envelope.rs"]
mod envelope;

use super::Case;
use alloy_primitives::{U256, keccak256};
use alloy_rlp::encode;
use alloy_trie::root::ordered_trie_root_encoded;
use envelope::list;
use sha2::{Digest, Sha256};
use std::{error::Error, fs, path::Path};

const INPUTS: &str = include_str!("../../../../docs/benchmarks/evm/inputs.csv");

pub(super) fn load(dir: &Path, budget: Option<usize>) -> Result<Vec<Case>, Box<dyn Error>> {
    let mut cases = Vec::new();
    let mut skipped = Vec::new();
    let mut total_gas = 0;
    for line in INPUTS.lines().skip(1) {
        let fields: Vec<_> = line.split(',').collect();
        let &[file, digest, number, count, gas, parent, child, ram_gib] = fields.as_slice() else {
            return Err("invalid mainnet manifest".into());
        };
        let required = ram_gib.parse::<usize>()?;
        if budget.is_some_and(|limit| required > limit) {
            skipped.push(number);
            continue;
        }
        let path = dir.join(file);
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if const_hex::encode(Sha256::digest(&bytes)) != digest {
            return Err(format!("SHA-256 mismatch for {file}").into());
        }
        let (case, height, txs, used) = decode(&bytes);
        if case.parent != const_hex::decode_to_array::<_, 32>(parent)?
            || case.child != const_hex::decode_to_array::<_, 32>(child)?
            || height != number.parse::<u64>()?
            || txs != count.parse::<usize>()?
            || used != gas.parse::<u64>()?
        {
            return Err(format!("block metadata mismatch for {file}").into());
        }
        total_gas += used;
        cases.push(case);
    }
    if let Some(limit) = budget {
        eprintln!(
            "max_ram_gib={limit} selected_blocks={} gas_per_pass={total_gas} skipped_blocks=[{}]",
            cases.len(),
            skipped.join(",")
        );
        if cases.is_empty() {
            eprintln!("No pinned blocks fit this RAM budget. Skipping the benchmark.");
        }
    }
    Ok(cases)
}

fn offset(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn number(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

// An SSZ list of variable-length items starts with one offset per item.
fn items(bytes: &[u8]) -> Vec<&[u8]> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let end = offset(bytes, 0);
    (0..end)
        .step_by(4)
        .map(|at| {
            let next = if at + 4 == end {
                bytes.len()
            } else {
                offset(bytes, at + 4)
            };
            &bytes[offset(bytes, at)..next]
        })
        .collect()
}

fn decode(bytes: &[u8]) -> (Case, u64, usize, u64) {
    // Skip the length and two format bytes, excluding trailing word padding.
    let input = &bytes[10..8 + number(bytes, 0) as usize];
    let envelope = &input[offset(input, 0)..offset(input, 4)];
    let payload = &envelope[offset(envelope, 0)..offset(envelope, 4)];
    let witness = items(&input[offset(input, 4)..]);
    let headers = items(witness[2]);
    let parent = keccak256(headers.last().unwrap());
    assert_eq!(parent.as_slice(), &payload[..32]);

    let start = offset(payload, 504);
    let end = offset(payload, 508);
    let transactions = items(&payload[start..end]);
    let (withdrawals, trailing) = payload[end..].as_chunks::<44>();
    assert!(trailing.is_empty(), "partial withdrawal in pinned payload");
    let withdrawals: Vec<_> = withdrawals
        .iter()
        .map(|w| {
            list(&[
                encode(number(w, 0)),
                encode(number(w, 8)),
                encode(&w[16..36]),
                encode(number(w, 36)),
            ])
        })
        .collect();
    let height = number(payload, 404);
    let gas = number(payload, 420);
    // Rebuild the Osaka header with trie roots over raw envelopes and RLP
    // withdrawals. All sampled blocks have empty execution requests.
    let header = list(&[
        encode(parent.as_slice()),
        encode(keccak256([0xc0]).as_slice()),
        encode(&payload[32..52]),
        encode(&payload[52..84]),
        encode(ordered_trie_root_encoded(&transactions).as_slice()),
        encode(&payload[84..116]),
        encode(&payload[116..372]),
        encode(0u64),
        encode(height),
        encode(number(payload, 412)),
        encode(gas),
        encode(number(payload, 428)),
        encode(&payload[offset(payload, 436)..start]),
        encode(&payload[372..404]),
        encode([0u8; 8]),
        encode(U256::from_le_slice(&payload[440..472])),
        encode(ordered_trie_root_encoded(&withdrawals).as_slice()),
        encode(number(payload, 512)),
        encode(number(payload, 520)),
        encode(&envelope[8..40]),
        encode(&Sha256::digest([])[..]),
    ]);
    let child = keccak256(&header);
    assert_eq!(child.as_slice(), &payload[472..504]);
    let body: Vec<_> = transactions
        .iter()
        .map(|&tx| if tx[0] < 128 { encode(tx) } else { tx.to_vec() })
        .collect();
    let hex = |values: Vec<&[u8]>| {
        values
            .into_iter()
            .map(const_hex::encode_prefixed)
            .collect::<Vec<_>>()
    };
    let json = serde_json::json!({
        "state": hex(items(witness[0])),
        "codes": hex(items(witness[1])),
        "headers": hex(headers),
    });
    let case = Case {
        parent: parent.into(),
        child: child.into(),
        block: list(&[header, list(&body), list(&[]), list(&withdrawals)]),
        witness: serde_json::to_vec(&json).unwrap(),
        expected: None,
    };
    (case, height, transactions.len(), gas)
}
