//! Typed candidate public claim for the pinned real tx0 admitted-message cut.
//! Expected outputs come from independent pinned input, never generated private
//! endpoints or a RootPublic witness report. Full MessageWitness validation and
//! proof remain mandatory; this constructor neither closes resources nor proves
//! transaction admission, state roots, bytecode execution or block validity.
use rcs::programs::evm::{
    admitted_message::AdmittedMessage, message_witness::MessageClaim,
    root_public::PublicClaims,
};
use rcs::{Error, ErrorPath, ErrorType, Result};
use serde_json::Value;

const BUNDLE_SHA: &str = "93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad";
const TX_HASH: &str = "0xad29c34823f2520465bb1e02280da53eb97d860aa101d741ff3ef29f7bcb1023";
const P0: &str = "0xe0ca52bd16db97b3f9e49602540dd0f922dd09215b4404d42de25313f3a3ffe4";
const Q0: &str = "0xa0dd5092261f0c623de4451b19434df239009839b33a5a3effb76491068ea8b9";
const EMPTY_HASH: [u64; 4] = [8933690324103308400, 16501389505681565499,
    10556012783764702144, 14254532742954296124];
pub const INITIAL_NEXT_OWNER: u64 = 1;

fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition { Ok(()) } else {
        Err(Error::new(ErrorPath::Witness, ErrorType::ProofRejected, reason))
    }
}

fn phase(boundaries: &Value) -> Result<&Value> {
    let phase = &boundaries["transactions"][0];
    require(boundaries["schema_version"] == 1 && boundaries["bundle_sha256"] == BUNDLE_SHA
        && phase["index"] == 0 && phase["transaction_hash"] == TX_HASH
        && phase["prepared_root"] == P0 && phase["message_root"] == Q0
        && phase["unused_gas"] == 54_021 && phase["raw_refund"] == 5_600,
        "tx0 claim phase identity, message roots or raw result differ")?;
    Ok(phase)
}

fn root(value: &Value) -> Result<[u64; 4]> {
    let text = value.as_str().unwrap_or("");
    require(text.len() == 66 && text.starts_with("0x") && text.is_ascii(),
        "tx0 claim root is not exactly 32 hexadecimal bytes")?;
    let mut limbs = [0; 4];
    for (index, limb) in limbs.iter_mut().enumerate() {
        let end = text.len() - 16 * index;
        *limb = u64::from_str_radix(&text[end - 16..end], 16).map_err(|_| {
            Error::new(ErrorPath::Witness, ErrorType::ProofRejected, "invalid tx0 claim root hex")
        })?;
    }
    Ok(limbs)
}

/// Independent expected values for the existing RootPublic helper. Hashes and
/// ordered topics are preserved exactly from candidate_message.expected; the
/// driver pins the complete boundary-input file, and RootPublic must bind the
/// actual generated log snapshots/output through its real hash/resource paths.
/// This function does not substitute host bytes for those generated histories.
pub fn public_claims(boundaries: &Value) -> Result<PublicClaims> {
    let phase = phase(boundaries)?;
    let expected: PublicClaims = serde_json::from_value(phase["candidate_message"]["expected"].clone())?;
    let summary = &expected.summary;
    require(summary.status == 0 && summary.unused_gas == 54_021
        && summary.refund_bits == 5_600 && summary.output_size == 0
        && summary.output_hash == EMPTY_HASH && summary.log_count == 7
        && expected.events.len() == 7, "tx0 independent public summary differs")?;
    for (index, event) in expected.events.iter().enumerate() {
        require(event.index as usize == index && event.address[2] <= u64::from(u32::MAX)
            && event.topic_count == [3, 3, 1, 3, 3, 1, 3][index]
            && event.data_length == [32, 32, 64, 128, 32, 64, 128][index]
            && event.topics[event.topic_count as usize..].iter().all(|topic| *topic == [0; 4]),
            "tx0 ordered public log shape or inactive topic padding differs")?;
    }
    Ok(expected)
}

/// `actual_admission` is the exact original prelude context. The final allocator
/// must be the actual surviving global [27,next_owner] after all execution,
/// snapshot/hash/trie jobs, not the prelude frontier or a guessed constant.
/// Shape/equality checks here do NOT authenticate that row: complete public
/// message closure must consume the initial boundary and emit this final one.
pub fn assemble(
    boundaries: &Value,
    actual_admission: AdmittedMessage,
    actual_final_allocator: &[u64],
) -> Result<MessageClaim> {
    let phase = phase(boundaries)?;
    let candidate = &phase["candidate_message"];
    let expected_admission: AdmittedMessage = serde_json::from_value(candidate["admission"].clone())?;
    require(serde_json::to_value(&actual_admission)? == serde_json::to_value(&expected_admission)?
        && actual_admission.run == 18_884_864 * 64
        && actual_admission.generation == actual_admission.run
        && actual_admission.initial_clock == 10 && actual_admission.gas == 126_817,
        "tx0 claim admission differs from the generated prelude context")?;
    require(actual_final_allocator.len() == 2 && actual_final_allocator[0] == 27
        && actual_final_allocator[1] > INITIAL_NEXT_OWNER,
        "tx0 claim needs the actual final global allocator packet")?;
    let old_root: [u64; 4] = serde_json::from_value(candidate["old_root"].clone())?;
    let new_root: [u64; 4] = serde_json::from_value(candidate["new_root"].clone())?;
    require(old_root == root(&phase["prepared_root"])? && new_root == root(&phase["message_root"])?,
        "tx0 claim uses a root outside the admitted P0 to Q0 message cut")?;
    let claim = MessageClaim { admission: actual_admission, old_root, new_root,
        initial_next_owner: INITIAL_NEXT_OWNER, final_next_owner: actual_final_allocator[1],
        expected: public_claims(boundaries)?, native_receipts: vec![] };
    // Public schema checks only: no private endpoint enters either boundary.
    claim.initial_boundary()?;
    claim.final_boundary()?;
    Ok(claim)
}
