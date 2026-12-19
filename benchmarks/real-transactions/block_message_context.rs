//! Hash-pinned block data and ordered candidate message claims, for any N.
//!
//! This is data-to-typed-claims plumbing. A fork label grants no execution or
//! source/key policy. Header/envelope/signature/state authentication, transaction
//! preparation/fees and native recovery remain independent obligations. Actual
//! component witnesses must still close under the separately selected fixed key.
//! No circuit namespace, clock, owner or private resource endpoint is invented.
use rcs::programs::evm::{
    admitted_message::{self, AdmittedMessage, MessageEnvironment},
    message_witness::MessageClaim,
    native_receipt::NativeReceiptV1,
    root_public::PublicClaims,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const EMPTY_HASH: [u64; 4] = [
    8933690324103308400,
    16501389505681565499,
    10556012783764702144,
    14254532742954296124,
];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BlockTarget {
    pub schema_version: u32,
    pub chain_id: u64,
    pub block_number: u64,
    pub block_hash: String,
    pub parent_hash: String,
    pub transaction_count: u32,
    pub fork_label: String,
    pub reference: String,
    pub bundle_sha256: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct InputPins {
    pub target_sha256: String,
    pub target_bytes: usize,
    pub bundle_sha256: String,
    pub bundle_bytes: usize,
    pub phases_sha256: String,
    pub phases_bytes: usize,
}

/// The outer producer supplies these independent public candidates. There are
/// deliberately no allocator/native/private-endpoint fields in this input.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    admission: AdmittedMessage,
    old_root: [u64; 4],
    new_root: [u64; 4],
    expected: PublicClaims,
}
#[derive(Deserialize)]
struct PhaseInput {
    index: u32,
    transaction_hash: String,
    prepared_root: String,
    message_root: String,
    unused_gas: u64,
    raw_refund: u64,
    candidate_message: Candidate,
}
#[derive(Deserialize)]
struct PhaseDocument {
    schema_version: u32,
    bundle_sha256: String,
    transactions: Vec<PhaseInput>,
}

pub struct MessagePhase {
    pub index: u32,
    pub transaction_hash: String,
    /// SHA256 of the exact original envelope bytes, not a transaction hash check.
    pub envelope_sha256: String,
    pub old_root: [u64; 4],
    pub new_root: [u64; 4],
    admission: AdmittedMessage,
    expected: PublicClaims,
}

/// Private fields prevent an unchecked context from being constructed directly.
pub struct BlockMessageContext {
    target: BlockTarget,
    pins: InputPins,
    phases: Vec<MessagePhase>,
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason.into())
}
fn require(condition: bool, reason: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(reason))
    }
}
fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest_text(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn check_pin(bytes: &[u8], expected: &str, label: &str) -> Result<()> {
    require(
        digest_text(expected) && sha256(bytes) == expected,
        &format!("{label} SHA256 differs"),
    )
}
fn text<'a>(value: &'a Value, label: &str) -> Result<&'a str> {
    value
        .as_str()
        .ok_or_else(|| invalid(format!("{label}: string missing")))
}
fn hex_bytes(text: &str, exact: Option<usize>) -> Result<Vec<u8>> {
    let raw = text
        .strip_prefix("0x")
        .ok_or_else(|| invalid("hex prefix missing"))?;
    require(
        raw.len() % 2 == 0
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "canonical lowercase hex bytes required",
    )?;
    if let Some(bytes) = exact {
        require(
            raw.len()
                == bytes
                    .checked_mul(2)
                    .ok_or_else(|| invalid("hex length overflow"))?,
            "hex byte width differs",
        )?;
    }
    (0..raw.len())
        .step_by(2)
        .map(|offset| {
            u8::from_str_radix(&raw[offset..offset + 2], 16)
                .map_err(|_| invalid("invalid hex byte"))
        })
        .collect()
}
fn quantity(value: &Value) -> Result<u64> {
    if let Some(number) = value.as_u64() {
        return Ok(number);
    }
    let raw = text(value, "quantity")?
        .strip_prefix("0x")
        .ok_or_else(|| invalid("quantity prefix missing"))?;
    require(
        !raw.is_empty()
            && (raw.len() == 1 || !raw.starts_with('0'))
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "canonical unsigned quantity required",
    )?;
    u64::from_str_radix(raw, 16).map_err(|_| invalid("quantity exceeds64bits"))
}
fn word(bytes: &[u8]) -> Result<[u64; 4]> {
    require(bytes.len() <= 32, "word exceeds256bits")?;
    let mut padded = [0; 32];
    padded[32 - bytes.len()..].copy_from_slice(bytes);
    Ok(std::array::from_fn(|index| {
        u64::from_be_bytes(padded[24 - 8 * index..32 - 8 * index].try_into().unwrap())
    }))
}
fn root(text: &str) -> Result<[u64; 4]> {
    word(&hex_bytes(text, Some(32))?)
}
fn header_word(value: &Value) -> Result<[u64; 4]> {
    if let Some(number) = value.as_u64() {
        return Ok([number, 0, 0, 0]);
    }
    let raw = text(value, "header quantity")?
        .strip_prefix("0x")
        .ok_or_else(|| invalid("header quantity prefix missing"))?;
    require(
        !raw.is_empty()
            && raw.len() <= 64
            && (raw.len() == 1 || !raw.starts_with('0'))
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "canonical header quantity exceeds256bits",
    )?;
    let mut limbs = [0; 4];
    for (index, limb) in limbs.iter_mut().enumerate() {
        let end = raw.len().saturating_sub(16 * index);
        if end != 0 {
            *limb = u64::from_str_radix(&raw[end.saturating_sub(16)..end], 16)
                .map_err(|_| invalid("invalid header quantity limb"))?;
        }
    }
    Ok(limbs)
}

/// Bind immutable fields to the actual pinned block labels. Blob base fee is
/// required to agree across messages but is NOT derived from a guessed fork
/// formula here. History entries are literal provided authority; their header
/// authentication remains an outer obligation.
fn block_environment(
    environment: &MessageEnvironment,
    bundle: &Value,
    target: &BlockTarget,
) -> Result<()> {
    let block = &bundle["block"];
    let coinbase = word(&hex_bytes(text(&block["miner"], "block miner")?, Some(20))?)?;
    require(
        environment.chain_id == [target.chain_id, 0, 0, 0]
            && environment.block_number == [target.block_number, 0, 0, 0]
            && environment.coinbase == coinbase[..3]
            && environment.timestamp == header_word(&block["timestamp"])?
            && environment.previous_randao == root(text(&block["mixHash"], "block randao")?)?
            && environment.gas_limit == header_word(&block["gasLimit"])?
            && environment.base_fee == header_word(&block["baseFeePerGas"])?,
        "candidate admission immutable block environment differs",
    )
}

/// Preserve the historical constructor's success/nonnegative-refund/output/log
/// domain. New status or refund profiles remain unsupported, even if a host
/// emitter can execute them. This does not infer fork-correct gas accounting.
fn expected_profile(expected: &PublicClaims, phase: &PhaseInput) -> Result<()> {
    let summary = &expected.summary;
    require(
        summary.status == 0
            && summary.unused_gas <= u64::from(u32::MAX)
            && summary.unused_gas == phase.unused_gas
            && summary.refund_bits == phase.raw_refund
            && summary.refund_bits < 1 << 63
            && summary.output_size < 1 << 26
            && (summary.output_size != 0 || summary.output_hash == EMPTY_HASH)
            && usize::try_from(summary.log_count).ok() == Some(expected.events.len()),
        "independent summary has an unsupported raw result/profile",
    )?;
    for (ordinal, event) in expected.events.iter().enumerate() {
        let ordinal = u32::try_from(ordinal).map_err(|_| invalid("log ordinal exceeds32bits"))?;
        require(
            event.index == ordinal
                && event.address[2] <= u64::from(u32::MAX)
                && event.topic_count <= 4
                && event.data_length < 1 << 26,
            "independent ordered log shape differs",
        )?;
        let topics =
            usize::try_from(event.topic_count).map_err(|_| invalid("topic count overflow"))?;
        require(
            event.topics[topics..].iter().all(|topic| *topic == [0; 4]),
            "inactive log topic padding differs",
        )?;
    }
    Ok(())
}

impl BlockMessageContext {
    /// Both SHA arguments are independently supplied operator inputs. The
    /// checked target supplies the third pin, for the complete bundle bytes.
    /// Phase metadata may carry additional provenance/accounting fields; only
    /// the typed fields above participate in these candidate message claims.
    pub fn from_pinned_json(
        target_json: &[u8],
        target_sha256: &str,
        bundle_json: &[u8],
        phases_json: &[u8],
        phases_sha256: &str,
    ) -> Result<Self> {
        check_pin(target_json, target_sha256, "target")?;
        check_pin(phases_json, phases_sha256, "phases")?;
        let target: BlockTarget = serde_json::from_slice(target_json)?;
        require(
            target.schema_version == 1
                && target.block_number > 0
                && !target.fork_label.is_empty()
                && target.fork_label.len() <= 4096
                && !target.reference.is_empty()
                && target.reference.len() <= 4096,
            "target identity schema/profile differs",
        )?;
        hex_bytes(&target.block_hash, Some(32))?;
        hex_bytes(&target.parent_hash, Some(32))?;
        check_pin(bundle_json, &target.bundle_sha256, "bundle")?;
        let bundle: Value = serde_json::from_slice(bundle_json)?;
        let document: PhaseDocument = serde_json::from_slice(phases_json)?;
        let n = usize::try_from(target.transaction_count)
            .map_err(|_| invalid("transaction count overflow"))?;
        let block = &bundle["block"];
        let parent = &bundle["parent_header"];
        require(
            quantity(&bundle["chain_id"])? == target.chain_id
                && quantity(&block["number"])? == target.block_number
                && quantity(&parent["number"])?.checked_add(1) == Some(target.block_number)
                && block["hash"] == target.block_hash
                && block["parentHash"] == target.parent_hash
                && parent["hash"] == target.parent_hash,
            "target/bundle chain, height or hash labels differ",
        )?;
        let entries = bundle["transactions"]
            .as_array()
            .ok_or_else(|| invalid("original transactions missing"))?;
        let body = block["transactions"]
            .as_array()
            .ok_or_else(|| invalid("full block transaction body missing"))?;
        require(
            document.schema_version == 1
                && document.bundle_sha256 == target.bundle_sha256
                && document.transactions.len() == n
                && entries.len() == n
                && body.len() == n,
            "complete ordered bundle/phase coverage differs",
        )?;
        let mut hashes = BTreeSet::new();
        let mut runs = BTreeSet::new();
        let mut generations = BTreeSet::new();
        let mut input_owners = BTreeSet::new();
        let mut histories = BTreeMap::new();
        let mut blob_base_fee = None;
        let mut phases = Vec::with_capacity(n);
        for (index, phase) in document.transactions.into_iter().enumerate() {
            let ordinal =
                u32::try_from(index).map_err(|_| invalid("transaction index overflow"))?;
            let entry = &entries[index];
            let transaction = &entry["original_transaction"];
            let envelope = &entry["signed_envelope"];
            hex_bytes(&phase.transaction_hash, Some(32))?;
            require(
                phase.index == ordinal
                    && quantity(&entry["index"])? == u64::from(ordinal)
                    && transaction == &body[index]
                    && transaction["hash"] == phase.transaction_hash
                    && envelope["transaction_hash"] == phase.transaction_hash
                    && hashes.insert(phase.transaction_hash.clone())
                    && transaction["blockHash"] == target.block_hash
                    && quantity(&transaction["blockNumber"])? == target.block_number
                    && quantity(&transaction["transactionIndex"])? == u64::from(ordinal),
                "ordered transaction/phase/body identity differs",
            )?;
            let encoded = hex_bytes(
                text(&envelope["raw_signed_transaction"], "signed envelope")?,
                None,
            )?;
            require(!encoded.is_empty(), "empty signed envelope")?;
            expected_profile(&phase.candidate_message.expected, &phase)?;
            let candidate = phase.candidate_message;
            require(
                candidate.old_root == root(&phase.prepared_root)?
                    && candidate.new_root == root(&phase.message_root)?,
                "candidate P/Q root byte and limb views differ",
            )?;
            admitted_message::normalize(&candidate.admission)?;
            block_environment(&candidate.admission.environment, &bundle, &target)?;
            require(
                runs.insert(candidate.admission.run)
                    && generations.insert(candidate.admission.generation),
                "block phases repeat a run or generation",
            )?;
            if !candidate.admission.input.bytes.is_empty() {
                require(
                    input_owners.insert(candidate.admission.input.owner),
                    "block phases repeat an input provider owner",
                )?;
            }
            require(
                candidate.expected.summary.unused_gas <= candidate.admission.gas,
                "unused gas exceeds admitted execution budget",
            )?;
            let fee = candidate.admission.environment.blob_base_fee;
            require(
                blob_base_fee.is_none_or(|previous| previous == fee),
                "same-block blob base fee differs",
            )?;
            blob_base_fee = Some(fee);
            for history in &candidate.admission.environment.block_hashes {
                if let Some(previous) = histories.insert(history.number, history.hash) {
                    require(
                        previous == history.hash,
                        "same-block supplied history values conflict",
                    )?;
                }
            }
            phases.push(MessagePhase {
                index: ordinal,
                transaction_hash: phase.transaction_hash,
                envelope_sha256: sha256(&encoded),
                old_root: candidate.old_root,
                new_root: candidate.new_root,
                admission: candidate.admission,
                expected: candidate.expected,
            });
        }
        let pins = InputPins {
            target_sha256: target_sha256.to_owned(),
            target_bytes: target_json.len(),
            bundle_sha256: target.bundle_sha256.clone(),
            bundle_bytes: bundle_json.len(),
            phases_sha256: phases_sha256.to_owned(),
            phases_bytes: phases_json.len(),
        };
        Ok(Self {
            target,
            pins,
            phases,
        })
    }
    pub fn target(&self) -> &BlockTarget {
        &self.target
    }
    pub fn pins(&self) -> &InputPins {
        &self.pins
    }
    pub fn len(&self) -> usize {
        self.phases.len()
    }
    pub fn is_empty(&self) -> bool {
        self.phases.is_empty()
    }
    pub fn phase(&self, index: usize) -> Result<&MessagePhase> {
        self.phases
            .get(index)
            .ok_or_else(|| invalid("message index outside checked block context"))
    }
    /// AdmittedMessage deliberately has no Clone requirement in the core API.
    pub fn admission(&self, index: usize) -> Result<AdmittedMessage> {
        Ok(serde_json::from_value(serde_json::to_value(
            &self.phase(index)?.admission,
        )?)?)
    }
    pub fn public_claims(&self, index: usize) -> Result<PublicClaims> {
        Ok(self.phase(index)?.expected.clone())
    }
    /// Only actual generated tag27 endpoints are accepted. The caller must
    /// check the provenance of those endpoints and later validate full message
    /// witnesses/prepare_many. No private intermediate state becomes authority.
    pub fn assemble(
        &self,
        index: usize,
        actual_admission: AdmittedMessage,
        actual_initial_allocator: &[u64],
        actual_final_allocator: &[u64],
        actual_native_receipts: Vec<NativeReceiptV1>,
    ) -> Result<MessageClaim> {
        let phase = self.phase(index)?;
        require(
            serde_json::to_value(&actual_admission)? == serde_json::to_value(&phase.admission)?,
            "actual admission differs from pinned ordered message context",
        )?;
        require(
            actual_initial_allocator.len() == 2
                && actual_initial_allocator[0] == 27
                && actual_final_allocator.len() == 2
                && actual_final_allocator[0] == 27
                && actual_initial_allocator[1] != 0
                && actual_final_allocator[1]
                    .checked_sub(actual_initial_allocator[1])
                    .is_some_and(|distance| distance > 0),
            "claim requires actual monotone allocator endpoints",
        )?;
        let claim = MessageClaim {
            admission: actual_admission,
            old_root: phase.old_root,
            new_root: phase.new_root,
            initial_next_owner: actual_initial_allocator[1],
            final_next_owner: actual_final_allocator[1],
            expected: phase.expected.clone(),
            native_receipts: actual_native_receipts,
        };
        claim.initial_boundary()?;
        claim.final_boundary()?;
        Ok(claim)
    }
}
