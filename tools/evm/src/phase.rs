//! Authenticated native phase advice; it never assigns component owners/clocks.
use crate::db::{trie_operation, StrictDb};
use alloy_primitives::{keccak256, Bytes, B256, U256};
use alloy_trie::nodes::TrieNode;
use anyhow::{ensure, Context, Result};
use revm::state::EvmState;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufWriter, Read},
    path::Path,
};
use tries::StatelessTrie;

const MAX_POOL_BYTES: usize = 1 << 30;
const MAX_POOL_NODES: usize = 2_000_000;
const MAX_POOL_FILE_BYTES: u64 = 3 << 30;
pub(crate) const NODE_POOL_FILE: &str = "state-node-preimages.json";

#[derive(Serialize)]
struct Node {
    rlp: Bytes,
    original_input: bool,
}
#[derive(Serialize)]
struct PoolFile<'a> {
    schema_version: u32,
    block_input_sha256: &'a str,
    scope: &'static str,
    nodes: &'a BTreeMap<B256, Node>,
    original_nodes: usize,
    raw_node_bytes: usize,
}

/// One deduplicated pool for the block. Stages contain roots/values, not copies
/// of this pool. Every insertion checks canonical node type and byte identity.
#[derive(Default)]
pub(crate) struct PhasePool {
    nodes: BTreeMap<B256, Node>,
    raw_bytes: usize,
    original_nodes: usize,
    phases: usize,
}
impl PhasePool {
    pub(crate) fn new(original: &[Bytes]) -> Result<Self> {
        let mut pool = Self::default();
        pool.extend(original.iter().cloned(), true)?;
        pool.original_nodes = pool.nodes.len();
        Ok(pool)
    }

    fn extend(&mut self, nodes: impl IntoIterator<Item = Bytes>, original: bool) -> Result<()> {
        for raw in nodes {
            // A bare RLP digest reference is not a trie-node preimage.
            let _: TrieNode = trie_operation("MPT_POOL_NODE", || alloy_rlp::decode_exact(&raw))?;
            let hash = keccak256(&raw);
            if let Some(old) = self.nodes.get(&hash) {
                ensure!(old.rlp == raw, "conflicting same-hash state node bytes");
                continue;
            }
            let bytes = self
                .raw_bytes
                .checked_add(raw.len())
                .context("node pool byte overflow")?;
            ensure!(
                bytes <= MAX_POOL_BYTES && self.nodes.len() < MAX_POOL_NODES,
                "authenticated node pool exceeds explicit bound"
            );
            self.nodes.insert(
                hash,
                Node {
                    rlp: raw,
                    original_input: original,
                },
            );
            self.raw_bytes = bytes;
        }
        Ok(())
    }

    pub(crate) fn observe(&mut self, db: &StrictDb, journal: &EvmState) -> Result<Value> {
        let (trie, root) = db.phase_state(journal)?;
        let mut accounts = BTreeMap::new();
        for (address, live) in journal {
            let account = trie_operation("MPT_PHASE_ACCOUNT", || trie.account(*address))?;
            let mut storage = BTreeMap::new();
            for key in live.storage.keys() {
                let value = if account.is_some() {
                    trie_operation("MPT_PHASE_STORAGE", || trie.storage(*address, *key))?
                } else {
                    U256::ZERO // The account's exclusion was authenticated above.
                };
                storage.insert(format!("0x{key:064x}"), value);
            }
            accounts.insert(format!("{address:#x}"), match account {
                Some(a) => json!({"exists":true,"nonce":a.nonce,"balance":a.balance,
                    "code_hash":a.code_hash,"storage_root":a.storage_root,"storage_values":storage}),
                None => json!({"exists":false,"storage_values":storage}),
            });
        }
        let nodes = trie_operation("MPT_PHASE_NODES", || trie.rlp_nodes())?;
        self.extend(nodes, false)?;
        self.phases = self.phases.checked_add(1).context("phase count overflow")?;
        Ok(
            json!({"state_root":root,"authenticated_account_values":accounts,
            "node_pool_file":NODE_POOL_FILE,"scope":"native authenticated phase advice; RCS closure still required"}),
        )
    }

    pub(crate) fn add_final(&mut self, db: &StrictDb) -> Result<()> {
        self.extend(db.state_nodes()?, false)
    }

    pub(crate) fn write(self, out: &Path, input_sha256: &str) -> Result<Value> {
        let path = out.join(NODE_POOL_FILE);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let count = self.nodes.len();
        {
            let mut writer = BufWriter::new(&file);
            serde_json::to_writer(
                &mut writer,
                &PoolFile {
                    schema_version: 1,
                    block_input_sha256: input_sha256,
                    scope: "shared internal WG node preimages; not component closure",
                    nodes: &self.nodes,
                    original_nodes: self.original_nodes,
                    raw_node_bytes: self.raw_bytes,
                },
            )?;
            use std::io::Write;
            writer.flush()?;
        }
        let file_bytes = file.metadata()?.len();
        ensure!(
            file_bytes <= MAX_POOL_FILE_BYTES,
            "serialized node pool exceeds explicit bound"
        );
        let mut input = File::open(&path)?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        Ok(
            json!({"file":NODE_POOL_FILE,"nodes":count,"original_nodes":self.original_nodes,
            "generated_nodes":count-self.original_nodes,"raw_bytes":self.raw_bytes,"file_bytes":file_bytes,
            "sha256":format!("{:x}",hash.finalize()),
            "authenticated_phases":self.phases,"max_raw_bytes":MAX_POOL_BYTES,
            "max_nodes":MAX_POOL_NODES,"max_file_bytes":MAX_POOL_FILE_BYTES}),
        )
    }
}
