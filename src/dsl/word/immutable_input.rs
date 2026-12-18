//! Public normalization for typed namespace-2 immutable input declarations.
//!
//! These bytes must come from the verifier's admitted input statement. This
//! helper does not authenticate a transaction, block or hash preimage. It
//! derives exact padded word facts and canonical byte-view metadata; later
//! admission must bind the view descriptor and any cryptographic commitment.
use super::{invalid, link::ResourceBoundary};
use crate::Result;
use std::collections::BTreeSet;

pub const FACT_CHANNEL: u64 = 101;
pub const FACT_KIND: u64 = 2;
pub const INPUT_NAMESPACE: u64 = 2;
pub const CURSOR_CHANNEL: u64 = 109;
pub const DEMAND_CHANNEL: u64 = 110;
pub const CELL_LIMIT: u64 = 1 << 59;

/// One canonical physical byte image. Subviews reuse its owner and facts.
/// Image owners are unique across the combined proof, including different
/// runs: history tuples do not contain a run word.
#[derive(Clone, Copy, Debug)]
pub struct PublicInputImage<'bytes> {
    pub run: u64,
    pub owner: u64,
    pub byte_base: u64,
    pub bytes: &'bytes [u8],
    /// Sparse touched physical keys. Input order is normalized; duplicates
    /// and keys outside the actual byte-image overlap are rejected.
    pub requested_keys: &'bytes [u64],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicInputView {
    pub run: u64,
    pub owner: u64,
    pub byte_base: u64,
    pub byte_length: u64,
    pub word_limit: u64,
}

impl PublicInputView {
    /// The exact full-image view. Per-word padding alone does not bind the
    /// semantic byte length; frame/code admission must bind this metadata.
    pub fn descriptor(&self) -> [u64; 4] {
        [
            self.owner,
            self.byte_base,
            self.byte_length,
            INPUT_NAMESPACE,
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub struct PublicInputBoundary {
    pub resources: ResourceBoundary,
    /// Same order as the caller's images, with explicit run/owner identities.
    pub views: Vec<PublicInputView>,
}

fn normalized_view(image: PublicInputImage<'_>) -> Result<PublicInputView> {
    let byte_length = u64::try_from(image.bytes.len())
        .map_err(|_| invalid("immutable input byte length exceeds u64"))?;
    let end = image
        .byte_base
        .checked_add(byte_length)
        .ok_or_else(|| invalid("immutable input byte endpoint overflows u64"))?;
    // Compute the ceil in u128: even a valid u64 endpoint may overflow if
    // rounded by adding 31 in u64. Empty images have no physical data cells.
    let word_limit = if byte_length == 0 {
        0
    } else {
        ((u128::from(end) + 31) / 32) as u64
    };
    Ok(PublicInputView {
        run: image.run,
        owner: image.owner,
        byte_base: image.byte_base,
        byte_length,
        word_limit,
    })
}

fn padded_word(image: PublicInputImage<'_>, key: u64) -> [u64; 4] {
    let mut result = [0; 4];
    let cell_start = u128::from(key) * 32;
    let base = u128::from(image.byte_base);
    for byte in 0..32usize {
        let address = cell_start + byte as u128;
        let value = address
            .checked_sub(base)
            .filter(|&offset| offset < image.bytes.len() as u128)
            .map_or(0, |offset| image.bytes[offset as usize]);
        // Physical bytes are big-endian; Word256's 64-bit limbs are little-endian.
        result[3 - byte / 8] |= u64::from(value) << (8 * (7 - byte % 8));
    }
    result
}

/// Construct the exact public fact/demand boundary from admitted bytes.
/// Work is proportional to images + requested keys; a huge byte base never
/// allocates a leading zero prefix. No caller-supplied data word or hash is
/// accepted as an alternative to the byte image.
/// Pass all canonical input images in the combined proof in this invocation
/// to check owner freshness globally. Individual logical views may then
/// reference the same canonical image without redeclaring it.
pub fn from_images(
    images: &[PublicInputImage<'_>],
    final_clock: u64,
) -> Result<PublicInputBoundary> {
    let mut result = PublicInputBoundary::default();
    let mut owners = BTreeSet::new();
    for &image in images {
        if !owners.insert(image.owner) {
            return Err(invalid(
                "immutable input owner repeats across input images/runs",
            ));
        }
        let view = normalized_view(image)?;
        result.resources.sends.push(vec![
            DEMAND_CHANNEL,
            image.run,
            image.owner,
            view.word_limit,
            final_clock,
        ]);
        let mut keys = BTreeSet::new();
        for &key in image.requested_keys {
            if !keys.insert(key) {
                return Err(invalid("immutable input requested key repeats"));
            }
            if key >= CELL_LIMIT
                || image.bytes.is_empty()
                || key < image.byte_base / 32
                || key >= view.word_limit
            {
                return Err(invalid(
                    "immutable input requested key does not overlap its admitted image",
                ));
            }
        }
        for key in keys {
            let mut fact = vec![FACT_CHANNEL, FACT_KIND, image.run, image.owner, key];
            fact.extend(padded_word(image, key));
            result.resources.sends.push(fact);
        }
        result.views.push(view);
    }
    result.resources.sends.sort();
    Ok(result)
}
