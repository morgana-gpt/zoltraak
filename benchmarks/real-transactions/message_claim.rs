//! Indexed candidate admitted-message claims for the pinned Shanghai block.
//! Existing tx0_message_claim.rs stays unchanged. Expected public values come
//! from pinned independent phase input, never generated private endpoints.
//! This constructor does not establish resource closure or transaction/block
//! admission; complete MessageWitness validation and proof remain mandatory.
use rcs::programs::evm::{
    admitted_message::AdmittedMessage, message_witness::MessageClaim,
    native_receipt::NativeReceiptV1, root_public::PublicClaims,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use serde_json::Value;

const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
const EMPTY_HASH: [u64; 4] = [8933690324103308400, 16501389505681565499,
    10556012783764702144, 14254532742954296124];
const BASE_RUN: u64 = 18_884_864 * 64;

fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition { Ok(()) } else {
        Err(Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason))
    }
}

fn phase(boundaries: &Value, index: usize) -> Result<&Value> {
    require(boundaries["schema_version"] == 1 && boundaries["bundle_sha256"] == BUNDLE_SHA
        && boundaries["transactions"].as_array().is_some_and(|items| items.len() == 30)
        && index < 30, "indexed claim requires the pinned complete block phase directory")?;
    let phase = &boundaries["transactions"][index];
    require(phase["index"].as_u64() == Some(index as u64)
        && phase["transaction_hash"].as_str().is_some_and(|text| text.len() == 66 && text.starts_with("0x")),
        "selected message phase index/hash differs")?;
    Ok(phase)
}

fn root(value: &Value) -> Result<[u64; 4]> {
    let text = value.as_str().unwrap_or("");
    require(text.len() == 66 && text.starts_with("0x") && text.is_ascii(), "message root must be exactly 32 hex bytes")?;
    let mut limbs = [0; 4];
    for (index, limb) in limbs.iter_mut().enumerate() {
        let end = text.len() - 16 * index;
        *limb = u64::from_str_radix(&text[end - 16..end], 16).map_err(|_| {
            Error::new(ErrorPath::Witness, ErrorType::ProofRejected, "invalid message root hex")
        })?;
    }
    Ok(limbs)
}

/// Independent expected RootPublic values for this exact phase/index. The
/// caller must hash-pin the full phase file and bind body/trace identity in the
/// indexed prelude/input gate. No public value is reconstructed from a witness.
/// The pinned block has successful messages and nonnegative raw refunds; other
/// status/refund profiles fail here rather than acquiring guessed semantics.
pub fn public_claims(boundaries: &Value, index: usize) -> Result<PublicClaims> {
    let phase = phase(boundaries, index)?;
    let expected: PublicClaims = serde_json::from_value(phase["candidate_message"]["expected"].clone())?;
    let summary = &expected.summary;
    require(summary.status == 0 && summary.unused_gas <= u64::from(u32::MAX)
        && Some(summary.unused_gas) == phase["unused_gas"].as_u64()
        && Some(summary.refund_bits) == phase["raw_refund"].as_u64() && summary.refund_bits < 1 << 63
        && summary.output_size < 1 << 26 && (summary.output_size != 0 || summary.output_hash == EMPTY_HASH)
        && expected.events.len() == summary.log_count as usize,
        "selected independent message summary has a different raw result/profile")?;
    for (ordinal, event) in expected.events.iter().enumerate() {
        require(event.index as usize == ordinal && event.address[2] <= u64::from(u32::MAX)
            && event.topic_count <= 4 && event.data_length < 1 << 26
            && event.topics[event.topic_count as usize..].iter().all(|topic| *topic == [0; 4]),
            "selected ordered log shape or inactive topic padding differs")?;
    }
    Ok(expected)
}

/// Both allocator packets must come from actual generated global endpoints.
/// For one aggregate proof the next message consumes the preceding message's
/// final packet; this function never resets the stream or manufactures a row.
/// Supplied native receipts must be actual emitted public rows and still need
/// the mandatory independent outer cryptographic checker (not implemented here).
pub fn assemble(
    boundaries: &Value,
    index: usize,
    actual_admission: AdmittedMessage,
    actual_initial_allocator: &[u64],
    actual_final_allocator: &[u64],
    actual_native_receipts: Vec<NativeReceiptV1>,
) -> Result<MessageClaim> {
    let phase = phase(boundaries, index)?;
    let candidate = &phase["candidate_message"];
    let expected_admission: AdmittedMessage = serde_json::from_value(candidate["admission"].clone())?;
    require(serde_json::to_value(&actual_admission)? == serde_json::to_value(&expected_admission)?
        && actual_admission.run == BASE_RUN + index as u64
        && actual_admission.generation == actual_admission.run
        && actual_admission.initial_clock == 10,
        "selected claim admission differs from the actual indexed prelude")?;
    require(actual_initial_allocator.len() == 2 && actual_initial_allocator[0] == 27
        && actual_final_allocator.len() == 2 && actual_final_allocator[0] == 27
        && actual_initial_allocator[1] != 0 && actual_final_allocator[1] > actual_initial_allocator[1],
        "indexed claim needs actual monotone initial/final global allocator packets")?;
    let old_root: [u64; 4] = serde_json::from_value(candidate["old_root"].clone())?;
    let new_root: [u64; 4] = serde_json::from_value(candidate["new_root"].clone())?;
    require(old_root == root(&phase["prepared_root"])? && new_root == root(&phase["message_root"])?,
        "selected claim roots are not the indexed P_i to Q_i cut")?;
    let expected = public_claims(boundaries, index)?;
    require(expected.summary.unused_gas <= actual_admission.gas, "unused gas exceeds admitted execution budget")?;
    let claim = MessageClaim { admission: actual_admission, old_root, new_root,
        initial_next_owner: actual_initial_allocator[1], final_next_owner: actual_final_allocator[1],
        expected, native_receipts: actual_native_receipts };
    claim.initial_boundary()?;
    claim.final_boundary()?;
    Ok(claim)
}
