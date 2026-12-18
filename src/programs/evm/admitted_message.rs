//! Normalize one authoritative literal message context into public packets.
//! This is public input preparation, not transaction validation or a witness
//! oracle for opening byte/history commitments.
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Address = [u64; 3];
pub type EvmWord = [u64; 4];

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Call,
    Create,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImmutableInput {
    pub owner: u64,
    pub offset: u64,
    pub bytes: Vec<u8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WarmSlot {
    pub owner: Address,
    pub slot: EvmWord,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BlockHash {
    pub number: EvmWord,
    pub hash: EvmWord,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MessageEnvironment {
    pub gas_price: EvmWord,
    pub coinbase: Address,
    pub timestamp: EvmWord,
    pub block_number: EvmWord,
    pub previous_randao: EvmWord,
    pub gas_limit: EvmWord,
    pub chain_id: EvmWord,
    pub base_fee: EvmWord,
    pub blob_base_fee: EvmWord,
    pub block_hashes: Vec<BlockHash>,
    pub blob_hashes: Vec<EvmWord>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AdmittedMessage {
    pub run: u64,
    pub generation: u64,
    pub initial_clock: u64,
    pub kind: MessageKind,
    pub caller: Address,
    pub target: Address,
    pub value: EvmWord,
    pub gas: u64,
    pub input: ImmutableInput,
    pub environment: MessageEnvironment,
    pub warm_accounts: Vec<Address>,
    pub warm_slots: Vec<WarmSlot>,
}

#[derive(Serialize)]
pub struct NormalizedMessage {
    /// Public89. Input size comes from the literal byte array.
    pub authorization: Vec<u64>,
    /// Public90. ORIGIN comes from caller, BLOB count from the same blob array.
    pub environment: Vec<u64>,
    /// Public101: headers, warm members, input words and block/blob history.
    pub auxiliary: Vec<Vec<u64>>,
}
impl NormalizedMessage {
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn input_boundary(&self) -> Vec<Vec<u64>> {
        std::iter::once(self.authorization.clone())
            .chain(std::iter::once(self.environment.clone()))
            .chain(self.auxiliary.iter().cloned())
            .collect()
    }
}

fn canonical_address(address: Address) -> Result<()> {
    if address[2] > u64::from(u32::MAX) {
        return Err(invalid("admitted-message address exceeds160 bits"));
    }
    Ok(())
}

fn address_word(address: Address) -> EvmWord {
    [address[0], address[1], address[2], 0]
}

/// Subtract a positive distance known to be at most the supplied Word256.
fn previous_block(mut number: EvmWord, distance: u64) -> EvmWord {
    let (low, mut borrow) = number[0].overflowing_sub(distance);
    number[0] = low;
    for limb in &mut number[1..] {
        let (difference, next_borrow) = limb.overflowing_sub(u64::from(borrow));
        *limb = difference;
        borrow = next_borrow;
    }
    debug_assert!(!borrow);
    number
}

fn history_packet(run: u64, namespace: u64, index: EvmWord, value: EvmWord) -> Vec<u64> {
    let mut packet = vec![101, 3, namespace, run];
    packet.extend(index);
    packet.extend(value);
    packet
}

/// Construct public packets from literal authoritative data. Fresh generations,
/// input-provider ownership and the transaction prelude remain admission
/// contracts; this function does not infer them from private execution hints.
pub fn normalize(message: &AdmittedMessage) -> Result<NormalizedMessage> {
    canonical_address(message.caller)?;
    canonical_address(message.target)?;
    canonical_address(message.environment.coinbase)?;
    let input_size = u64::try_from(message.input.bytes.len())
        .map_err(|_| invalid("admitted input length exceeds64 bits"))?;
    if message.initial_clock == 0 || message.gas >= 1 << 32 {
        return Err(invalid("admitted-message clock/gas outside profile"));
    }
    if input_size > 0 && message.input.offset.checked_add(input_size).is_none() {
        return Err(invalid("admitted input endpoint exceeds64 bits"));
    }
    let kind = match message.kind {
        MessageKind::Call => 0,
        MessageKind::Create => {
            if message.target != [0; 3] || input_size > 49152 {
                return Err(invalid("admitted CREATE target/initcode outside profile"));
            }
            1
        }
    };
    let mut authorization = vec![
        89,
        message.run,
        message.generation,
        message.initial_clock,
        kind,
    ];
    authorization.extend(message.caller);
    authorization.extend(message.target);
    authorization.extend(message.value);
    authorization.extend([
        message.gas,
        message.input.owner,
        message.input.offset,
        input_size,
    ]);

    let context = &message.environment;
    let blob_count = u64::try_from(context.blob_hashes.len())
        .map_err(|_| invalid("admitted blob count exceeds64 bits"))?;
    let mut environment = vec![90, message.run];
    for value in [
        address_word(message.caller),
        context.gas_price,
        address_word(context.coinbase),
        context.timestamp,
        context.block_number,
        context.previous_randao,
        context.gas_limit,
        context.chain_id,
        context.base_fee,
        context.blob_base_fee,
        [blob_count, 0, 0, 0],
    ] {
        environment.extend(value);
    }
    let mut auxiliary: Vec<_> = [12, 13, 14]
        .into_iter()
        .map(|namespace| vec![101, 0, namespace, message.run, message.generation])
        .collect();

    let mut warm_accounts = BTreeSet::new();
    for &owner in &message.warm_accounts {
        canonical_address(owner)?;
        if !warm_accounts.insert((owner[2], owner[1], owner[0])) {
            return Err(invalid("duplicate public warm account"));
        }
    }
    for (high, middle, low) in warm_accounts {
        let mut packet = vec![
            101,
            1,
            14,
            message.run,
            message.generation,
            low,
            middle,
            high,
        ];
        packet.extend([0; 4]);
        auxiliary.push(packet);
    }
    let mut warm_slots = BTreeSet::new();
    for entry in &message.warm_slots {
        canonical_address(entry.owner)?;
        let mut reversed = [0; 7];
        reversed[..3].copy_from_slice(&[entry.owner[2], entry.owner[1], entry.owner[0]]);
        reversed[3..].copy_from_slice(&[
            entry.slot[3],
            entry.slot[2],
            entry.slot[1],
            entry.slot[0],
        ]);
        if !warm_slots.insert(reversed) {
            return Err(invalid("duplicate public warm slot"));
        }
    }
    for reversed in warm_slots {
        let mut packet = vec![101, 1, 13, message.run, message.generation];
        packet.extend([reversed[2], reversed[1], reversed[0]]);
        packet.extend([reversed[6], reversed[5], reversed[4], reversed[3]]);
        auxiliary.push(packet);
    }

    // Pack only the intersecting words, with canonical zero boundary padding.
    // This is one linear pass; full64-bit offsets never become an allocation size.
    let mut byte_position = 0;
    let mut word_index = message.input.offset / 32;
    let mut in_word_offset = (message.input.offset % 32) as usize;
    while byte_position < message.input.bytes.len() {
        let mut bytes = [0u8; 32];
        let copied = (32 - in_word_offset).min(message.input.bytes.len() - byte_position);
        bytes[in_word_offset..in_word_offset + copied]
            .copy_from_slice(&message.input.bytes[byte_position..byte_position + copied]);
        let mut packet = vec![101, 2, message.run, message.input.owner, word_index];
        for limb in bytes.chunks_exact(8).rev() {
            packet.push(u64::from_be_bytes(limb.try_into().unwrap()));
        }
        auxiliary.push(packet);
        byte_position += copied;
        word_index += 1;
        in_word_offset = 0;
    }

    let window = if context.block_number[1..] == [0; 3] {
        context.block_number[0].min(256)
    } else {
        256
    };
    let in_window: BTreeSet<_> = (1..=window)
        .map(|distance| previous_block(context.block_number, distance))
        .collect();
    let mut block_hashes = BTreeMap::new();
    for entry in &context.block_hashes {
        if !in_window.contains(&entry.number) {
            return Err(invalid("authoritative block-hash index outside previous256 blocks"));
        }
        if block_hashes.insert(entry.number, entry.hash).is_some() {
            return Err(invalid("duplicate authoritative block-hash index"));
        }
    }
    for distance in 1..=window {
        let index = previous_block(context.block_number, distance);
        // Omission declares no history value. An actual BLOCKHASH read of a
        // missing in-window index must therefore fail full resource closure;
        // it cannot acquire authority from an invented zero default.
        if let Some(&value) = block_hashes.get(&index) {
            auxiliary.push(history_packet(message.run, 18, index, value));
        }
    }
    for (index, &value) in context.blob_hashes.iter().enumerate() {
        auxiliary.push(history_packet(
            message.run,
            19,
            [index as u64, 0, 0, 0],
            value,
        ));
    }
    Ok(NormalizedMessage {
        authorization,
        environment,
        auxiliary,
    })
}

/// A batch gives each message its own fresh generation and immutable provider.
/// Sharing one provider requires a separate single declaration, not two norms.
pub fn normalize_batch(messages: &[AdmittedMessage]) -> Result<Vec<NormalizedMessage>> {
    let mut runs = BTreeSet::new();
    let mut generations = BTreeSet::new();
    let mut input_owners = BTreeSet::new();
    for message in messages {
        if !runs.insert(message.run) || !generations.insert(message.generation) {
            return Err(invalid("admitted batch repeats a run or fresh generation"));
        }
        if !message.input.bytes.is_empty() && !input_owners.insert(message.input.owner) {
            return Err(invalid("admitted batch repeats an immutable provider"));
        }
    }
    messages.iter().map(normalize).collect()
}

pub fn normalize_json(json: &str) -> Result<NormalizedMessage> {
    let message: AdmittedMessage = serde_json::from_str(json)?;
    normalize(&message)
}
