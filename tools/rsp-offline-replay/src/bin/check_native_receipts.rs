//! Deterministic outer check for the bounded NativeReceiptV1 ECRECOVER ABI.
//! This binary does not authenticate a message proof, its key or raw host data.
//! `--input` takes a JSON array of exact 32-word rows or typed variable fields;
//! `--host-input` takes the separately scoped raw host native-receipt array.
use alloy_primitives::{keccak256, uint, PrimitiveSignature, B256, U256};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Write, path::PathBuf};

const TAG: u64 = 0x4e41_5449_5645_3031;
const COST: u64 = 3_000;
const ORDER: U256 = uint!(0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141_U256);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TypedReceipt {
    run: u64,
    child: u64,
    start_clock: u64,
    end_clock: u64,
    gas_in: u64,
    gas_out: u64,
    input_words: [u64; 16],
    output_words: [u64; 4],
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Receipt {
    Row([u64; 32]),
    Typed(TypedReceipt),
}

impl Receipt {
    fn row(self) -> [u64; 32] {
        match self {
            Self::Row(row) => row,
            Self::Typed(receipt) => {
                let mut row = [0; 32];
                row[..12].copy_from_slice(&[
                    TAG,
                    1,
                    receipt.run,
                    receipt.child,
                    receipt.start_clock,
                    receipt.end_clock,
                    1,
                    receipt.gas_in,
                    receipt.gas_out,
                    128,
                    32,
                    1,
                ]);
                row[12..28].copy_from_slice(&receipt.input_words);
                row[28..].copy_from_slice(&receipt.output_words);
                row
            }
        }
    }
}

/// This is host observation data, NOT the public proof ABI. Do not synthesize
/// a run/child/clock identity from host frame numbers and call it proof-bound.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostReceipt {
    transaction_index: u64,
    transaction_hash: String,
    host_frame_id: u64,
    parent_host_frame_id: Option<u64>,
    code_address: String,
    caller: String,
    scheme: String,
    gas_limit: u64,
    input: String,
    output: String,
    result: String,
    gas_remaining: u64,
    output_keccak: String,
}

fn decode_hex<const N: usize>(text: &str, label: &str) -> Result<[u8; N]> {
    let body = text
        .strip_prefix("0x")
        .with_context(|| format!("{label}: missing 0x prefix"))?;
    ensure!(body.len() == 2 * N, "{label}: expected {N} bytes");
    let bytes = hex::decode(body).with_context(|| format!("{label}: invalid hex"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("{label}: wrong width"))
}

/// The legacy ABI uses LE64 limbs of each BE256 chunk; chunk order is byte order.
fn decode_words<const N: usize>(words: &[u64]) -> Result<[u8; N]> {
    ensure!(N % 32 == 0 && words.len() * 8 == N, "word/byte ABI width");
    let mut bytes = [0; N];
    for (chunk, output) in words.chunks_exact(4).zip(bytes.chunks_exact_mut(32)) {
        for (&word, target) in chunk.iter().rev().zip(output.chunks_exact_mut(8)) {
            target.copy_from_slice(&word.to_be_bytes());
        }
    }
    Ok(bytes)
}

fn gas_shape(gas_in: u64, gas_out: u64) -> Result<()> {
    ensure!(
        gas_in <= u64::from(u32::MAX),
        "gas exceeds bounded message profile"
    );
    ensure!(
        gas_in.checked_sub(COST) == Some(gas_out),
        "ECRECOVER gas debit must be 3000"
    );
    Ok(())
}

/// Raw prehash, never EIP-191 message-prefix recovery. Scalar bounds precede
/// normalization. Alloy 0.8.26 normalizes high-s AND flips recovery parity;
/// transaction admission's high-s rejection must not be used here.
fn check_recovery(input: &[u8; 128], supplied_output: &[u8; 32]) -> Result<bool> {
    ensure!(
        input[32..63].iter().all(|&byte| byte == 0),
        "v word has nonzero high padding"
    );
    ensure!(matches!(input[63], 27 | 28), "v must be exactly 27 or 28");
    let r = U256::from_be_slice(&input[64..96]);
    let s = U256::from_be_slice(&input[96..128]);
    ensure!(
        r != U256::ZERO && r < ORDER && s != U256::ZERO && s < ORDER,
        "r/s outside secp256k1 scalar domain; invalid/empty recovery is unsupported"
    );
    let high_s = s > (ORDER >> 1);
    let signature = PrimitiveSignature::new(r, s, input[63] == 28).normalized_s();
    let address = signature
        .recover_address_from_prehash(&B256::from_slice(&input[..32]))
        .context("invalid recovery; successful-empty output is outside this bounded receipt")?;
    let mut expected = [0; 32];
    expected[12..].copy_from_slice(address.as_slice());
    ensure!(
        *supplied_output == expected,
        "recovered padded address differs from all 32 output bytes"
    );
    Ok(high_s)
}

fn check_public(
    data: &[u8],
    expected_runs: &BTreeSet<u64>,
    expected_count: usize,
) -> Result<Value> {
    let receipts: Vec<Receipt> = serde_json::from_slice(data).context("public receipt JSON")?;
    ensure!(
        receipts.len() == expected_count,
        "public receipt count mismatch"
    );
    let mut identities = BTreeSet::new();
    let mut checked = Vec::with_capacity(receipts.len());
    let mut high_s_count = 0;
    for (index, receipt) in receipts.into_iter().enumerate() {
        let row = receipt.row();
        for (at, constant) in [(0, TAG), (1, 1), (6, 1), (9, 128), (10, 32), (11, 1)] {
            ensure!(
                row[at] == constant,
                "receipt {index}: wrong fixed header word {at}"
            );
        }
        ensure!(
            expected_runs.contains(&row[2]),
            "receipt {index}: wrong run"
        );
        ensure!(
            row[3] != 0 && row[4] != 0 && row[5] > row[4],
            "receipt {index}: owner/clock shape"
        );
        ensure!(
            identities.insert((row[2], row[3], row[4])),
            "duplicate native invocation"
        );
        gas_shape(row[7], row[8]).with_context(|| format!("receipt {index}"))?;
        let input = decode_words::<128>(&row[12..28])?;
        let output = decode_words::<32>(&row[28..])?;
        let high_s = check_recovery(&input, &output).with_context(|| format!("receipt {index}"))?;
        high_s_count += usize::from(high_s);
        checked.push(json!({"run":row[2], "child":row[3], "start_clock":row[4],
            "end_clock":row[5], "input_keccak":format!("{:#x}",keccak256(input)),
            "output":format!("0x{}",hex::encode(output)), "high_s":high_s}));
    }
    Ok(
        json!({"mode":"public_native_receipt_v1", "expected_runs":expected_runs,
        "checked_count":checked.len(), "high_s_count":high_s_count, "receipts":checked,
        "scope":"Deterministic bounded ECRECOVER check only. Caller must verify the fixed-key message proof binding these exact public rows and invocation completeness."}),
    )
}

fn check_host(data: &[u8], expected_count: usize) -> Result<Value> {
    let receipts: Vec<HostReceipt> =
        serde_json::from_slice(data).context("raw host receipt JSON")?;
    ensure!(
        receipts.len() == expected_count,
        "host receipt count mismatch"
    );
    let mut identities = BTreeSet::new();
    let mut checked = Vec::with_capacity(receipts.len());
    let mut high_s_count = 0;
    for (index, receipt) in receipts.into_iter().enumerate() {
        ensure!(
            identities.insert((receipt.transaction_index, receipt.host_frame_id)),
            "duplicate host invocation"
        );
        let mut address_one = [0; 20];
        address_one[19] = 1;
        ensure!(
            decode_hex::<20>(&receipt.code_address, "code address")? == address_one,
            "host target is not address 1"
        );
        decode_hex::<20>(&receipt.caller, "caller")?;
        decode_hex::<32>(&receipt.transaction_hash, "transaction hash")?;
        ensure!(
            receipt.result == "Return",
            "host receipt is outside successful-return domain"
        );
        gas_shape(receipt.gas_limit, receipt.gas_remaining)?;
        let input = decode_hex::<128>(&receipt.input, "native input")?;
        let output = decode_hex::<32>(&receipt.output, "native output")?;
        ensure!(
            decode_hex::<32>(&receipt.output_keccak, "output hash")? == keccak256(output).0,
            "host output hash mismatch"
        );
        let high_s =
            check_recovery(&input, &output).with_context(|| format!("host receipt {index}"))?;
        high_s_count += usize::from(high_s);
        checked.push(json!({"transaction_index":receipt.transaction_index,
            "transaction_hash":receipt.transaction_hash, "host_frame_id":receipt.host_frame_id,
            "parent_host_frame_id":receipt.parent_host_frame_id, "scheme":receipt.scheme,
            "input_keccak":format!("{:#x}",keccak256(input)),
            "output":format!("0x{}",hex::encode(output)), "high_s":high_s}));
    }
    Ok(
        json!({"mode":"unbound_host_native_bytes", "checked_count":checked.len(),
        "high_s_count":high_s_count, "receipts":checked,
        "scope":"Host byte/gas cryptographic check only; no run/child/clock authority, message-proof binding or authenticated transaction identity is inferred."}),
    )
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut input, mut host_input, mut output, mut count) = (None, None, None, None);
    let mut runs = BTreeSet::new();
    while let Some(option) = args.next() {
        let value = args
            .next()
            .with_context(|| format!("{option}: missing argument"))?;
        match option.as_str() {
            "--input" => {
                ensure!(input.is_none(), "duplicate --input");
                input = Some(PathBuf::from(value));
            }
            "--host-input" => {
                ensure!(host_input.is_none(), "duplicate --host-input");
                host_input = Some(PathBuf::from(value));
            }
            "--output" => {
                ensure!(output.is_none(), "duplicate --output");
                output = Some(PathBuf::from(value));
            }
            "--run" => {
                ensure!(runs.insert(value.parse::<u64>()?), "duplicate --run");
            }
            "--expected-count" => {
                ensure!(count.is_none(), "duplicate --expected-count");
                count = Some(value.parse::<usize>()?);
            }
            _ => bail!("unknown option {option}"),
        }
    }
    let count = count.context("required: --expected-count N; --input also requires --run R")?;
    let (path, host) = match (input, host_input) {
        (Some(path), None) => (path, false),
        (None, Some(path)) => (path, true),
        _ => bail!("provide exactly one of --input or --host-input"),
    };
    let data = fs::read(&path).context("read receipt file")?;
    let mut report = if host {
        ensure!(
            runs.is_empty(),
            "host observations have no proof-bound run; omit --run"
        );
        check_host(&data, count)?
    } else {
        ensure!(
            !runs.is_empty(),
            "public receipts require independent --run R (repeat for multiple runs)"
        );
        check_public(&data, &runs, count)?
    };
    report["input_sha256"] = json!(hex::encode(Sha256::digest(&data)));
    let encoded = serde_json::to_string_pretty(&report)? + "\n";
    if let Some(path) = output {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .context("create fresh report file")?;
        file.write_all(encoded.as_bytes())?;
    }
    print!("{encoded}");
    Ok(())
}
