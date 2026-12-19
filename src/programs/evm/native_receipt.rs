//! Public native-call obligations for a deterministic outer verifier.
//! Shape validation is not secp256k1 verification. A message proof binding
//! these bytes is conditional on the outer verifier checking every receipt.
use crate::{Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};

#[path = "native_receipt_v2.rs"]
mod v2;
pub use v2::{
    NATIVE_RECEIPT_V2_HEADER_WORDS, NATIVE_RECEIPT_V2_TAG, NATIVE_RECEIPT_V2_WORD_WORDS,
    NativeOutputV2, NativeReceiptV2,
};
pub(crate) use v2::{V2_HEADER_FIXED_WORDS, V2_WORD_FIXED_WORDS};

/// Resource-packet domain, distinct from arithmetic specialization identifiers.
pub const NATIVE_RECEIPT_TAG: u64 = 0x4e41_5449_5645_3031;
pub const NATIVE_RECEIPT_WORDS: usize = 32;
pub const ECRECOVER_GAS: u64 = 3_000;

pub(crate) const FIXED_WORDS: &[(usize, u64)] = &[
    (0, NATIVE_RECEIPT_TAG),
    (1, 1), // Version.
    (6, 1), // ECRECOVER address.
    (9, 128),
    (10, 32),
    (11, 1), // Successful 32-byte recovery, not invalid-signature empty output.
];

fn invalid(reason: &'static str) -> Error {
    Error::new(ErrorPath::ComponentCheck, ErrorType::ProofRejected, reason)
}

/// The first bounded receipt supports successful 128-byte -> 32-byte ECRECOVER.
/// Each consecutive 32-byte chunk is a big-endian integer represented by four
/// little-endian u64 limbs. Input chunks themselves remain in byte order.
/// The fixed tuple header is not supplied by deserialized advice.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NativeReceiptV1 {
    pub run: u64,
    pub child: u64,
    pub start_clock: u64,
    pub end_clock: u64,
    pub gas_in: u64,
    pub gas_out: u64,
    pub input_words: [u64; 16],
    pub output_words: [u64; 4],
}

impl NativeReceiptV1 {
    /// Only the bounded transport/gas shape, never the recovery predicate.
    /// In particular, high-s signatures are allowed by this precompile even
    /// though transaction admission has its separate low-s rule.
    pub fn check_shape(&self) -> Result<()> {
        if self.child == 0 || self.start_clock == 0 || self.end_clock <= self.start_clock {
            return Err(invalid("native receipt owner/clock shape"));
        }
        if self.gas_in > u64::from(u32::MAX)
            || self.gas_in.checked_sub(ECRECOVER_GAS) != Some(self.gas_out)
        {
            return Err(invalid("native receipt gas shape"));
        }
        Ok(())
    }

    pub fn to_tuple(&self) -> Vec<u64> {
        let mut tuple = vec![
            NATIVE_RECEIPT_TAG,
            1,
            self.run,
            self.child,
            self.start_clock,
            self.end_clock,
            1,
            self.gas_in,
            self.gas_out,
            128,
            32,
            1,
        ];
        tuple.extend(self.input_words);
        tuple.extend(self.output_words);
        tuple
    }

    /// Exact raw bytes for the independent outer ECRECOVER checker.
    pub fn input_bytes(&self) -> [u8; 128] {
        let mut bytes = [0; 128];
        for (words, output) in self
            .input_words
            .chunks_exact(4)
            .zip(bytes.chunks_exact_mut(32))
        {
            decode_chunk(words, output);
        }
        bytes
    }

    pub fn output_bytes(&self) -> [u8; 32] {
        let mut bytes = [0; 32];
        decode_chunk(&self.output_words, &mut bytes);
        bytes
    }
}

fn decode_chunk(words: &[u64], bytes: &mut [u8]) {
    for (&word, output) in words.iter().rev().zip(bytes.chunks_exact_mut(8)) {
        output.copy_from_slice(&word.to_be_bytes());
    }
}
