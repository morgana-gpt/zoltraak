//! Internal WG advice emitter; native execution never replaces RCS validation.
use crate::{db::StrictDb, input::LinkedHistory, phase::PhasePool, resource_advice, trace};
use alloy_consensus::{proofs, transaction::SignerRecoverable, Block, Transaction, TxEnvelope};
use alloy_eips::{Decodable2718, Encodable2718};
use alloy_evm::{
    block::BlockExecutor,
    eth::{
        receipt_builder::AlloyReceiptBuilder, EthBlockExecutionCtx, EthBlockExecutor, EthEvmBuilder,
    },
    Evm, EvmEnv,
};
use alloy_primitives::{keccak256, Bloom, Bytes};
use alloy_rpc_types_debug::ExecutionWitness;
use anyhow::{ensure, Context, Result};
use reth_chainspec::{EthChainSpec, MAINNET};
use reth_consensus::{Consensus, HeaderValidator};
use reth_ethereum_consensus::EthBeaconConsensus;
use reth_primitives_traits::{SealedBlock, SealedHeader};
use revm::{primitives::hardfork::SpecId, state::EvmState};
use serde_json::{json, Value};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Instant,
};

fn write(path: impl AsRef<Path>, value: &Value) -> Result<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(&serde_json::to_vec_pretty(value)?)?;
    f.write_all(b"\n")?;
    Ok(())
}
pub(crate) fn delta(state: &EvmState) -> BTreeMap<String, Value> {
    state.iter().filter(|(_,a)|a.is_touched()).map(|(address,a)|{
        let deleted=a.is_selfdestructed()||a.is_empty();
        (format!("{address:#x}"),json!({"exists":!deleted,
            "nonce":if deleted{0}else{a.info.nonce},"balance":if deleted{alloy_primitives::U256::ZERO}else{a.info.balance},
            "code_hash":if deleted{alloy_primitives::KECCAK256_EMPTY}else{a.info.code_hash},
            "storage_reset":deleted||a.is_created(),
            "storage_changes":a.changed_storage_slots().map(|(slot,value)|
                (format!("0x{slot:064x}"),format!("{:#x}",value.present_value()))).collect::<BTreeMap<_,_>>()}) )
    }).collect()
}

/// Explicit supported native execution profile; no fixture-specific selection.
#[derive(Clone, Copy, Debug)]
pub enum ExecutionProfile {
    MainnetOsaka,
}

/// Internal WG execution stage. Input byte identities only label emitted advice;
/// the caller validates them at the I/O boundary. State comes only from the
/// signed block, linked parent/history and authenticated execution witness.
#[allow(clippy::too_many_arguments)]
pub fn execute_for_witness(
    profile: ExecutionProfile,
    block: Block<TxEnvelope>,
    witness: &ExecutionWitness,
    history: LinkedHistory,
    out: &Path,
    input_sha256: &str,
    extra: Option<(&str, &str)>,
) -> Result<Value> {
    match profile {
        ExecutionProfile::MainnetOsaka => {}
    }
    let (parent, hashes) = history.for_header(&block.header)?;
    ensure!(
        block.header.block_access_list_hash.is_none() && block.header.slot_number.is_none(),
        "later fork header unsupported"
    );
    ensure!(!out.exists(), "fresh output required");
    let actual_block_hash = block.header.hash_slow();
    let raw_signed_transactions = block
        .body
        .transactions
        .iter()
        .map(|tx| Bytes::from(tx.encoded_2718()))
        .collect::<Vec<_>>();
    let chain = MAINNET.clone();
    let validator = EthBeaconConsensus::new(chain.clone());
    let sealed = SealedBlock::seal_slow(block.clone());
    let parent = SealedHeader::seal_slow(parent);
    validator.validate_header(sealed.sealed_header())?;
    validator.validate_header_against_parent(sealed.sealed_header(), &parent)?;
    validator.validate_block_pre_execution(&sealed)?;
    let mut txs = Vec::with_capacity(block.body.transactions.len());
    for (i, (tx, bytes)) in block
        .body
        .transactions
        .iter()
        .zip(&raw_signed_transactions)
        .enumerate()
    {
        let mut remainder = bytes.as_ref();
        let decoded = alloy_consensus::TxEnvelope::decode_2718(&mut remainder)?;
        ensure!(
            remainder.is_empty() && decoded == *tx && tx.encoded_2718() == bytes.as_ref(),
            "original envelope {i}"
        );
        txs.push(
            tx.clone()
                .try_into_recovered()
                .with_context(|| format!("signed envelope {i}"))?,
        );
    }
    let params = chain
        .blob_params_at_timestamp(block.header.timestamp)
        .context("upstream blob schedule missing")?;
    let env = EvmEnv::for_eth_block(&block.header, chain.as_ref(), 1, Some(params));
    ensure!(
        env.cfg_env.spec == SpecId::OSAKA,
        "actual upstream mainnet fork is not Osaka"
    );
    let actual_blob_price = env
        .block_env
        .blob_excess_gas_and_price
        .as_ref()
        .map(|b| b.blob_gasprice);
    let mut db = StrictDb::new(witness, parent.state_root, hashes)?;
    let phase_pool = PhasePool::new(&witness.state)?;
    let ctx = EthBlockExecutionCtx {
        parent_hash: block.header.parent_hash,
        parent_beacon_block_root: block.header.parent_beacon_block_root,
        ommers: &block.body.ommers,
        withdrawals: block
            .body
            .withdrawals
            .as_ref()
            .map(|w| Cow::Borrowed(w.as_slice())),
        extra_data: block.header.extra_data.clone(),
        tx_count_hint: Some(txs.len()),
        slot_number: None,
    };
    let evm = EthEvmBuilder::new(&mut db, env)
        .activate_inspector(trace::Trace::with_phase_pool(phase_pool))
        .build();
    let mut executor =
        EthBlockExecutor::new(evm, ctx, chain.as_ref(), AlloyReceiptBuilder::default());
    let hooks = Arc::new(Mutex::new(Vec::<Value>::new()));
    let hook_sink = hooks.clone();
    executor.set_state_hook(Some(Box::new(
        move |source: alloy_evm::block::StateChangeSource, state: &EvmState| {
            hook_sink
                .lock()
                .expect("observer mutex")
                .push(json!({"source":format!("{source:?}"),"accounts":delta(state)}));
        },
    )));
    fs::create_dir(out)?;
    let started = Instant::now();
    executor.apply_pre_execution_changes()?;
    executor.evm().db().check()?;
    write(
        out.join("pre-execution-effects.json"),
        &json!({"schema_version":1,
        "scope":"upstream system-state effects; no RCS authority","changes":std::mem::take(&mut *hooks.lock().unwrap())}),
    )?;
    let mut summaries = Vec::new();
    let mut cumulative = 0u64;
    for (index, tx) in txs.iter().enumerate() {
        let advice = resource_advice::ResourceAdvice::new(executor.evm().db());
        executor.evm_mut().inspector_mut().begin(advice);
        let tx_started = Instant::now();
        let hash = keccak256(&raw_signed_transactions[index]);
        let executed = match executor.execute_transaction_without_commit(tx) {
            Ok(value) => value,
            Err(error) => {
                let partial =
                    executor
                        .evm_mut()
                        .inspector_mut()
                        .finish(out, index, hash, input_sha256)?;
                write(
                    out.join("failed-transaction.json"),
                    &json!({"index":index,"hash":hash,
                    "error":format!("{error:?}"),"partial_host_trace":partial,
                    "scope":"strict execution failure; incomplete workload; no missing value inferred"}),
                )?;
                return Err(anyhow::anyhow!("actual transaction {index}: {error}"));
            }
        };
        let result = &executed.result.result;
        let signed = &block.body.transactions[index];
        let changes = delta(&executed.result.state);
        let mut row = json!({"index":index,"hash":hash,"recovered_sender":tx.signer(),
            "raw_signed_transaction":raw_signed_transactions[index],"transaction":signed,
            "nonce":signed.nonce(),"chain_id":signed.chain_id(),"gas_limit":signed.gas_limit(),
            "max_fee_per_gas":signed.max_fee_per_gas().to_string(),
            "max_priority_fee_per_gas":signed.max_priority_fee_per_gas().map(|v|v.to_string()),
            "max_fee_per_blob_gas":signed.max_fee_per_blob_gas().map(|v|v.to_string()),
            "effective_gas_price":signed.effective_gas_price(block.header.base_fee_per_gas).to_string(),
            "blob_base_fee":actual_blob_price.map(|v|v.to_string()),
            "destination":signed.kind(),"value":signed.value(),"input":signed.input(),
            "access_list":signed.access_list(),"authorization_list":signed.authorization_list(),
            "blob_versioned_hashes":signed.blob_versioned_hashes(),
            "success":result.is_success(),"halt":result.is_halt(),
            "charged_gas":result.tx_gas_used(),"result_gas":result.gas(),
            "native_total_gas_spent":result.gas().total_gas_spent(),
            "native_eip3529_capped_refund_before_floor":result.gas().inner_refunded(),
            "native_effective_refund_after_floor":result.gas().final_refunded(),
            "calldata_floor_gas":result.gas().floor_gas(),
            "output":result.output(),"logs":result.logs().iter().map(|log|json!({
                "address":log.address,"topics":log.data.topics(),"data":log.data.data})).collect::<Vec<_>>(),
            "scope":"actual upstream user transaction; internal WG advice, not RCS validation"});
        let gas = executor.commit_transaction(executed)?;
        executor.evm().db().check()?;
        cumulative = cumulative
            .checked_add(gas.tx_gas_used())
            .context("gas sum overflow")?;
        row["cumulative_charged_gas"] = json!(cumulative);
        row["host_execution_ms"] = json!(tx_started.elapsed().as_secs_f64() * 1000.0);
        let observed = executor
            .evm_mut()
            .inspector_mut()
            .finish(out, index, hash, input_sha256)?;
        row["raw_refund_before_cap"] = observed["raw_refund_before_cap"].clone();
        row["unused_execution_gas"] = observed["unused_execution_gas"].clone();
        write(
            out.join(format!("root-stages-{index:02}.json")),
            &json!({"schema_version":1,
            "transaction_index":index,"transaction_hash":hash,"block_input_sha256":input_sha256,
            "scope":"readonly native journal stages; native advice, no RCS authority",
            "stages":observed["root_stages"]}),
        )?;
        let complete =
            observed["trace_complete"] == true && observed["resource_capture_complete"] == true;
        let frontier_count = observed["known_unsupported_frontiers"]
            .as_array()
            .map_or(0, Vec::len);
        row["trace"] = observed;
        write(out.join(format!("transaction-{index:02}.json")), &row)?;
        write(
            out.join(format!("state-delta-{index:02}.json")),
            &json!({"schema_version":1,
            "block_input_sha256":input_sha256,"transaction_index":index,"transaction_hash":hash,
            "accounts":changes,"scope":"actual full upstream transaction delta including fees; before post-block system calls/withdrawals"}),
        )?;
        write(
            out.join(format!("state-hooks-{index:02}.json")),
            &json!({"schema_version":1,
            "changes":std::mem::take(&mut *hooks.lock().unwrap()),"native_advice_only":true}),
        )?;
        summaries.push(json!({"index":index,"hash":hash,"capture_complete":complete,
            "known_frontiers":frontier_count,"charged_gas":gas.tx_gas_used(),"saved_rcs_witness_complete":false}));
        eprintln!(
            "actual transaction {index}/{} captured (complete={complete})",
            txs.len()
        );
    }
    let (mut evm, result) = executor.finish()?;
    evm.db().check()?;
    let mut phase_pool = evm.inspector_mut().take_phase_pool()?;
    drop(evm);
    let receipt_root = proofs::calculate_receipt_root(&result.receipts);
    let bloom = result
        .receipts
        .iter()
        .fold(Bloom::ZERO, |b, r| b | *r.logs_bloom());
    let requests_hash = result.requests.requests_hash();
    ensure!(
        result.receipts.len() == txs.len()
            && result.gas_used == block.header.gas_used
            && Some(result.blob_gas_used) == block.header.blob_gas_used
            && receipt_root == block.header.receipts_root
            && bloom == block.header.logs_bloom
            && Some(requests_hash) == block.header.requests_hash,
        "native reference/header comparison mismatch"
    );
    let final_state_root = db.reconstruct_state_root()?;
    ensure!(
        final_state_root == block.header.state_root,
        "committed execution state root/header mismatch"
    );
    phase_pool.add_final(&db)?;
    let phase_node_pool = phase_pool.write(out, input_sha256)?;
    write(
        out.join("post-execution-effects.json"),
        &json!({"schema_version":1,
        "changes":std::mem::take(&mut *hooks.lock().unwrap()),"native_advice_only":true}),
    )?;
    write(
        out.join("final-account-changes.json"),
        &json!({"schema_version":1,"accounts":db.final_changes(),
        "scope":"actual pre/user/post execution and withdrawals effects; upstream final root matches header",
        "parent_state_root":parent.state_root,"expected_final_state_root":block.header.state_root,
        "reconstructed_final_state_root":final_state_root}),
    )?;
    write(
        out.join("receipts.json"),
        &serde_json::to_value(&result.receipts)?,
    )?;
    write(
        out.join("requests.json"),
        &serde_json::to_value(result.requests.iter().collect::<Vec<_>>())?,
    )?;
    let complete = summaries.iter().all(|r| r["capture_complete"] == true);
    let report = json!({"schema_version":1,"scope":"internal WG advice emitter and separate native reference comparisons; no RCS proof",
        "block_input_sha256":input_sha256,"parent_state_root":parent.state_root,"mpt_witness_root_checked_by_upstream":true,
        "state_trie_implementation":"pinned-tries-zeth",
        "phase_node_pool":phase_node_pool,
        "supplemental_history":extra.map(|(path,sha)|json!({"path":path,"sha256":sha})),
        "block_number":block.header.number,"block_hash":actual_block_hash,"transaction_count":txs.len(),
        "spec":"OSAKA","reth_revision":"d58c6e3d0723a28f655e89da83c3738e47dcc364",
        "blob_params":{"target_blob_count":params.target_blob_count,"max_blob_count":params.max_blob_count,
            "update_fraction":params.update_fraction,"min_blob_fee":params.min_blob_fee,
            "max_blobs_per_tx":params.max_blobs_per_tx,"blob_base_cost":params.blob_base_cost},
        "gas_used":result.gas_used,"blob_gas_used":result.blob_gas_used,"receipt_root":receipt_root,
        "actual_block_blob_base_fee":actual_blob_price.map(|v|v.to_string()),

        "proof_node_source":{"block_input_sha256":input_sha256,"json_path":"execution_witness.state"},
        "logs_bloom":bloom,"requests_hash":requests_hash,"strict_db_reads":db.reads,
        "transactions":summaries,"all_user_capture_complete":complete,
        "pre_post_system_effects_recorded":true,"system_opcode_traces_recorded":false,
        "native_execution_seconds_observation":started.elapsed().as_secs_f64(),
        "native_header_comparisons_passed":true,"saved_rcs_witness_complete":false,
        "rcs_proof_verified":false,"final_state_root_reconstructed":true,"final_state_root":final_state_root,
        "consensus_attestation_verified":false,"full_block_accepted":false});
    write(out.join("report.json"), &report)?;
    Ok(report)
}
