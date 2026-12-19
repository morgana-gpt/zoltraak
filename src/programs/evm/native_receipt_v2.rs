//! Variable-byte native I/O obligations. These checks establish shape and exact
//! byte transport only. An independent established precompile implementation
//! must discharge the public operation before it is considered checked.
use super::{decode_chunk, invalid};
use crate::Result;
use serde::{Deserialize, Serialize};

/// Ends in low bit one, statically disjoint from packed execution-control tag2.
pub const NATIVE_RECEIPT_V2_TAG: u64 = 0x4e41_5449_5645_3231;
pub const NATIVE_RECEIPT_V2_HEADER_WORDS: usize = 15;
pub const NATIVE_RECEIPT_V2_WORD_WORDS: usize = 11;
pub(crate) const V2_HEADER_FIXED_WORDS: &[(usize, u64)] = &[(0, NATIVE_RECEIPT_V2_TAG), (1, 2)];
pub(crate) const V2_WORD_FIXED_WORDS: &[(usize, u64)] = &[(0, NATIVE_RECEIPT_V2_TAG), (1, 2)];

/// Advice returned by the existing native library. The component frontend binds
/// its bytes/gas/status to a public receipt; this type itself grants no authority.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NativeOutputV2 {
    /// 1 = success, 0 = halt. Fatal library errors and reverts are not encoded.
    pub status: u64,
    pub gas_out: u64,
    pub output: Vec<u8>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NativeReceiptV2 {
    pub run: u64,
    pub child: u64,
    pub start_clock: u64,
    pub end_clock: u64,
    pub address: [u64; 3],
    pub gas_in: u64,
    pub gas_out: u64,
    /// 1 = success, including a successful empty output; 0 = halt/all gas burnt.
    pub status: u64,
    pub input_offset_low5: u64,
    pub input_len: u64,
    pub output_len: u64,
    /// Whole authenticated RAM words covering the input, beginning at floor
    /// (descriptor offset /32). Prefix/suffix bytes are not native arguments.
    pub input_words: Vec<[u64; 4]>,
    /// Output begins at byte zero. Its final word has canonical zero padding.
    pub output_words: Vec<[u64; 4]>,
}

impl NativeReceiptV2 {
    pub fn check_shape(&self) -> Result<()> {
        if self.child == 0
            || self.start_clock == 0
            || self.end_clock <= self.start_clock
            || self.address[2] > u64::from(u32::MAX)
            || self.gas_in > u64::from(u32::MAX)
            || self.gas_out > self.gas_in
            || self.status > 1
            || self.input_offset_low5 >= 32
        {
            return Err(invalid("native V2 owner/clock/address/gas/length shape"));
        }
        let input_count = if self.input_len == 0 {
            0
        } else {
            // The descriptor length is full64, including root namespace2.
            // Its covering sum is65 bits; no CALL-memory cap is inferred here.
            (u128::from(self.input_offset_low5) + u128::from(self.input_len)).div_ceil(32) as u64
        };
        if self.input_words.len() as u64 != input_count
            || self.output_words.len() as u64 != self.output_len.div_ceil(32)
            || (self.status == 0 && (self.gas_out != 0 || self.output_len != 0))
        {
            return Err(invalid("native V2 covering words or halt output"));
        }
        let end = self
            .start_clock
            .checked_add(1)
            .and_then(|clock| clock.checked_add(input_count))
            .and_then(|clock| clock.checked_add(self.output_words.len() as u64));
        if end != Some(self.end_clock) {
            return Err(invalid("native V2 public cursor endpoint differs"));
        }
        if self.output_len % 32 != 0 {
            let mut last = [0; 32];
            decode_chunk(self.output_words.last().unwrap(), &mut last);
            if last[(self.output_len % 32) as usize..]
                .iter()
                .any(|&byte| byte != 0)
            {
                return Err(invalid(
                    "native V2 output tail is not canonical zero padding",
                ));
            }
        }
        Ok(())
    }

    pub fn header_tuple(&self) -> Vec<u64> {
        let mut row = vec![
            NATIVE_RECEIPT_V2_TAG,
            2,
            self.run,
            self.child,
            self.start_clock,
            self.end_clock,
        ];
        row.extend(self.address);
        row.extend([
            self.gas_in,
            self.gas_out,
            self.status,
            self.input_offset_low5,
            self.input_len,
            self.output_len,
        ]);
        row
    }

    /// Header plus input direction0 / output direction1 word rows. Shape fixes
    /// their exact count, identity, order, indices and output padding.
    pub fn to_tuples(&self) -> Result<Vec<Vec<u64>>> {
        self.check_shape()?;
        let mut rows = Vec::with_capacity(1 + self.input_words.len() + self.output_words.len());
        rows.push(self.header_tuple());
        for (direction, words) in [(0, &self.input_words), (1, &self.output_words)] {
            for (index, word) in words.iter().enumerate() {
                let mut row = vec![
                    NATIVE_RECEIPT_V2_TAG,
                    2,
                    self.run,
                    self.child,
                    self.start_clock,
                    direction,
                    index as u64,
                ];
                row.extend(word);
                rows.push(row);
            }
        }
        Ok(rows)
    }

    pub fn input_bytes(&self) -> Result<Vec<u8>> {
        self.check_shape()?;
        let length = usize::try_from(self.input_len)
            .map_err(|_| invalid("native V2 input exceeds platform byte length"))?;
        Ok(slice_words(
            &self.input_words,
            self.input_offset_low5 as usize,
            length,
        ))
    }
    pub fn output_bytes(&self) -> Result<Vec<u8>> {
        self.check_shape()?;
        let length = usize::try_from(self.output_len)
            .map_err(|_| invalid("native V2 output exceeds platform byte length"))?;
        Ok(slice_words(&self.output_words, 0, length))
    }
}

fn slice_words(words: &[[u64; 4]], skip: usize, length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(length);
    for (index, word) in words.iter().enumerate() {
        let mut bytes = [0; 32];
        decode_chunk(word, &mut bytes);
        let start = if index == 0 { skip } else { 0 };
        let copied = (length - out.len()).min(32 - start);
        out.extend_from_slice(&bytes[start..start + copied]);
    }
    out
}
