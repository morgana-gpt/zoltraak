//! Signature-only canonical decoding. No EVM execution, state or receipt oracle.
use alloy_consensus::{Transaction, TxEnvelope};
use alloy_eips::eip2718::{Decodable2718, Encodable2718};
use alloy_primitives::keccak256;
use anyhow::{ensure, Context, Result};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

fn read_bounded(path: &str) -> Result<Vec<u8>> {
    let mut raw = vec![];
    fs::File::open(path)?.take((8 << 20) + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() <= 8 << 20, "signed envelope file exceeds 8 MiB");
    Ok(raw)
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    ensure!(args.len() == 2, "RAW_ENVELOPES_JSON FRESH_OUTPUT_JSON");
    let output = Path::new(&args[1]);
    ensure!(!output.exists(), "fresh signature output required");
    let raw_file = read_bounded(&args[0])?;
    let envelopes: Vec<String> = serde_json::from_slice(&raw_file)?;
    ensure!(!envelopes.is_empty() && envelopes.len() <= 30, "bounded envelope count 1..30");
    let mut transactions = vec![];
    for (index, text) in envelopes.iter().enumerate() {
        let raw = hex::decode(text.strip_prefix("0x").context("envelope must have 0x prefix")?)?;
        ensure!(!raw.is_empty() && raw.len() <= 128 << 10, "bounded envelope bytes");
        let mut bytes = raw.as_slice();
        let tx = TxEnvelope::decode_2718(&mut bytes)?;
        ensure!(bytes.is_empty() && tx.encoded_2718() == raw, "noncanonical/trailing envelope");
        let kind = match &tx {
            TxEnvelope::Legacy(_) => 0,
            TxEnvelope::Eip2930(_) => 1,
            TxEnvelope::Eip1559(_) => 2,
            _ => anyhow::bail!("unsupported historical transaction type"),
        };
        ensure!(tx.chain_id() == Some(1), "protected mainnet chain ID required");
        // Alloy recovery normalizes high-s. Reject it BEFORE transaction recovery.
        ensure!(tx.signature().normalize_s().is_none(), "noncanonical high-s transaction signature");
        let sender = tx.recover_signer()?;
        let target = tx.to().context("initial outer profile supports CALL transactions only")?;
        let access = tx.access_list().map(|list| list.iter().map(|item| {
            json!({"address":format!("{:#x}",item.address),
                "storageKeys":item.storage_keys.iter().map(|key|format!("{key:#x}")).collect::<Vec<_>>()})
        }).collect::<Vec<_>>()).unwrap_or_default();
        transactions.push(json!({"index":index,"hash":format!("{:#x}",keccak256(&raw)),
            "raw_signed_transaction":format!("0x{}",hex::encode(&raw)),"type":kind,"chainId":1,
            "from":format!("{sender:#x}"),"to":format!("{target:#x}"),"nonce":tx.nonce(),
            "gas":tx.gas_limit(),"value":format!("{:#x}",tx.value()),
            "input":format!("0x{}",hex::encode(tx.input())),"accessList":access,
            "maximum_fee_per_gas":tx.max_fee_per_gas().to_string(),
            "priority_fee_per_gas":tx.max_priority_fee_per_gas().map(|p|p.to_string())}));
    }
    // No input-provided sender, status, decoded transaction or verified flag exists.
    fs::write(output, serde_json::to_vec_pretty(&json!({"schema_version":1,
        "scope":"Canonical protected historical types0/1/2 signature recovery only",
        "input_sha256":format!("{:x}",Sha256::digest(&raw_file)),"transactions":transactions,
        "no_evm_execution":true,"no_state_or_admission_validation":true}))?)?;
    Ok(())
}
