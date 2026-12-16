//! Canonical transport for the hot execution-control record.
//! The Lean circuit descriptors keep their named scalar fields. At the
//! matrix boundary gas32, height11 and paid-memory21 share one word.
use crate::dsl::{Builder, Word};
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};

pub const LEGACY_WORDS: usize = 11;
pub const WORDS: usize = 9;
pub const HEIGHT_BITS: u8 = 11;
pub const MEMORY_BITS: u8 = 21;

/// Widths describe the wire representation. Opcode-specific stack bounds and
/// dispatch validity are still checked by their own component constraints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionControl {
    pub dispatch: u64,
    pub run: u64,
    pub clock: u64,
    pub frame: u64,
    pub code: u64,
    pub pc: u64,
    pub gas: u32,
    pub height: u16,
    pub code_size: u64,
    pub memory_words: u32,
}

fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}

impl ExecutionControl {
    pub fn to_tuple(&self) -> Result<Vec<u64>> {
        if self.height >= 1 << HEIGHT_BITS || self.memory_words >= 1 << MEMORY_BITS {
            return Err(invalid("execution-control packed field width"));
        }
        let packed = u64::from(self.gas)
            | (u64::from(self.height) << 32)
            | (u64::from(self.memory_words) << 43);
        Ok(vec![
            2,
            self.dispatch,
            self.run,
            self.clock,
            self.frame,
            self.code,
            self.pc,
            packed,
            self.code_size,
        ])
    }

    pub fn from_tuple(tuple: &[u64]) -> Result<Self> {
        if tuple.len() != WORDS || tuple[0] != 2 {
            return Err(invalid("execution-control tuple shape"));
        }
        let packed = tuple[7];
        Ok(Self {
            dispatch: tuple[1],
            run: tuple[2],
            clock: tuple[3],
            frame: tuple[4],
            code: tuple[5],
            pc: tuple[6],
            gas: packed as u32,
            height: ((packed >> 32) & ((1 << HEIGHT_BITS) - 1)) as u16,
            code_size: tuple[8],
            memory_words: (packed >> 43) as u32,
        })
    }
}

/// Computed fields are checked before packing. Direct incoming fields already
/// use canonical narrow projections at the netlist boundary. The encoding is
/// injective on this checked domain, not on arbitrary legacy host arguments.
pub(crate) fn pack_words(builder: &mut Builder, words: Vec<Word>) -> Result<Vec<Word>> {
    if words.len() != LEGACY_WORDS {
        return Err(invalid("source execution-control tuple shape"));
    }
    for (word, width) in [
        (words[7], 32),
        (words[8], HEIGHT_BITS),
        (words[10], MEMORY_BITS),
    ] {
        builder.assert_unsigned(word, width);
    }
    let bits: Vec<_> = (0..32)
        .map(|i| words[7].bit(i))
        .chain((0..HEIGHT_BITS).map(|i| words[8].bit(i)))
        .chain((0..MEMORY_BITS).map(|i| words[10].bit(i)))
        .collect();
    let packed = builder.pack_bits(&bits);
    let mut result = words[..7].to_vec();
    result.extend([packed, words[9]]);
    Ok(result)
}
