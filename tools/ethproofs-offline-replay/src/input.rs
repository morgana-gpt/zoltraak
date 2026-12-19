use alloy_consensus::{Block, Header, TxEnvelope};
use alloy_primitives::{Bytes, Sealable, B256};
use alloy_rlp::{Decodable, Encodable};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read};
#[derive(Deserialize)]
pub struct Candidate {
    pub schema_version: u32,
    pub raw_block_rlp: Bytes,
    #[serde(default)]
    pub block_hash: Option<B256>,
    #[serde(default)]
    pub raw_header_rlp: Option<Bytes>,
    #[serde(default)]
    pub raw_signed_transactions: Option<Vec<Bytes>>,
    pub execution_witness: alloy_rpc_types_debug::ExecutionWitness,
}
/// Canonically decoded ancestor chain bound to one target header. Private
/// fields prevent a caller from using unchecked BLOCKHASH map entries.
pub struct LinkedHistory {
    target: B256,
    parent: Header,
    hashes: BTreeMap<u64, B256>,
}
impl LinkedHistory {
    pub(crate) fn for_header(self, header: &Header) -> Result<(Header, BTreeMap<u64, B256>)> {
        ensure!(
            self.target == header.hash_slow(),
            "history belongs to another target"
        );
        Ok((self.parent, self.hashes))
    }
}
pub fn pinned(path: &str, hash: &str, maximum: usize) -> Result<Vec<u8>> {
    ensure!(
        hash.len() == 64
            && hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "SHA256 syntax"
    );
    let file = fs::File::open(path)?;
    ensure!(file.metadata()?.len() <= maximum as u64, "input byte bound");
    let mut raw = Vec::new();
    file.take(maximum as u64 + 1).read_to_end(&mut raw)?;
    ensure!(
        raw.len() <= maximum && format!("{:x}", Sha256::digest(&raw)) == hash,
        "input byte pin mismatch"
    );
    Ok(raw)
}
pub fn decode_exact<T: Decodable + Encodable>(raw: &[u8]) -> Result<T> {
    let mut remaining = raw;
    let value = T::decode(&mut remaining)?;
    ensure!(
        remaining.is_empty() && alloy_rlp::encode(&value) == raw,
        "noncanonical/trailing RLP"
    );
    Ok(value)
}
pub fn block(candidate: &Candidate) -> Result<Block<TxEnvelope>> {
    let block: Block<TxEnvelope> = decode_exact(&candidate.raw_block_rlp)?;
    ensure!(candidate.schema_version == 1, "input schema version");
    if let Some(expected) = candidate.block_hash {
        ensure!(
            block.header.hash_slow() == expected,
            "block hash label mismatch"
        );
    }
    if let Some(raw) = &candidate.raw_header_rlp {
        ensure!(
            alloy_rlp::encode(&block.header) == raw.as_ref(),
            "header bytes mismatch"
        );
    }
    if let Some(raw) = &candidate.raw_signed_transactions {
        use alloy_eips::Encodable2718;
        ensure!(
            raw.len() == block.body.transactions.len(),
            "redundant signed-envelope count mismatch"
        );
        for (tx, bytes) in block.body.transactions.iter().zip(raw) {
            ensure!(
                tx.encoded_2718() == bytes.as_ref(),
                "redundant signed envelope mismatch"
            );
        }
    }
    ensure!(
        block.header.block_access_list_hash.is_none() && block.header.slot_number.is_none(),
        "later fork header unsupported"
    );
    Ok(block)
}

pub fn history(
    candidate: &Candidate,
    header: &Header,
    extra: Option<(&str, &str)>,
) -> Result<LinkedHistory> {
    let mut raw = candidate.execution_witness.headers.clone();
    ensure!(
        !raw.is_empty() && raw.len() <= 256,
        "bounded original history required"
    );
    if let Some((path, sha)) = extra {
        let value: serde_json::Value = serde_json::from_slice(&pinned(path, sha, 4 << 20)?)?;
        ensure!(
            value["schema_version"] == 1
                && value["header_schema"] == "osaka"
                && value["target"]["number"] == header.number
                && value["target"]["hash"] == format!("{:#x}", header.hash_slow())
                && value["target"]["parent_hash"] == format!("{:#x}", header.parent_hash),
            "supplemental target identity"
        );
        let rows = value["ancestors"].as_array().context("ancestor array")?;
        ensure!(rows.len() <= 256, "ancestor count bound");
        for row in rows {
            let bytes: Bytes = serde_json::from_value(row["rlp"].clone())?;
            let h: Header = decode_exact(&bytes)?;
            ensure!(
                row["number"] == h.number
                    && row["hash"] == format!("{:#x}", h.hash_slow())
                    && row["parent_hash"] == format!("{:#x}", h.parent_hash),
                "ancestor labels differ"
            );
            raw.push(bytes);
        }
    }
    let mut headers = BTreeMap::<B256, Header>::new();
    for bytes in raw {
        let h: Header = decode_exact(&bytes)?;
        ensure!(
            (header.number.saturating_sub(256)..header.number).contains(&h.number),
            "ancestor outside BLOCKHASH window"
        );
        if let Some(old) = headers.insert(h.hash_slow(), h.clone()) {
            ensure!(old == h, "conflicting ancestor");
        }
    }
    let parent = headers
        .get(&header.parent_hash)
        .context("actual parent preimage missing")?
        .clone();
    let mut next = header.parent_hash;
    let mut number = header.number.checked_sub(1).context("genesis")?;
    let mut hashes = BTreeMap::new();
    while let Some(h) = headers.remove(&next) {
        ensure!(h.number == number, "ancestry number/link mismatch");
        hashes.insert(number, next);
        next = h.parent_hash;
        let Some(previous) = number.checked_sub(1) else {
            break;
        };
        number = previous;
    }
    ensure!(
        headers.is_empty(),
        "unlinked ancestor cannot authorize BLOCKHASH"
    );
    Ok(LinkedHistory {
        target: header.hash_slow(),
        parent,
        hashes,
    })
}
