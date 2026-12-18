//! Compact dyadic primary tiling of component-local F64 word frames.
//!
//! Within each tile the visit coordinates are low and word coordinates high.
//! Largest tiles are packed first, so every source offset is aligned without
//! holes. The storage cost is exactly Σ component_width · public_visit_count.
use crate::{Error, ErrorPath, Result};
use serde::Serialize;
use std::{cmp::Reverse, collections::BTreeMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Interval {
    pub start: u32,
    pub log_size: u8,
}

impl Interval {
    pub fn size(self) -> usize {
        1usize << self.log_size
    }
}

/// The canonical aligned dyadic partition of [0,bound), in increasing order.
pub fn intervals(bound: u32) -> Vec<Interval> {
    let mut start = 0u32;
    let mut out = Vec::with_capacity(bound.count_ones() as usize);
    for bit in (0..u32::BITS).rev() {
        if bound >> bit & 1 != 0 {
            out.push(Interval {
                start,
                log_size: bit as u8,
            });
            start += 1u32 << bit;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrimaryTile {
    pub component: u32,
    pub word_start: u32,
    pub word_log: u8,
    pub visit_start: u32,
    pub visit_log: u8,
    pub source_offset: usize,
}

impl PrimaryTile {
    pub fn words(self) -> usize {
        1usize << (self.word_log + self.visit_log)
    }
}

/// A public, derived permutation from local word frames to the compact PCS table.
#[derive(Clone, Debug)]
pub struct PrimaryLayout {
    widths: Vec<u32>,
    counts: Vec<u32>,
    word_intervals: Vec<Vec<Interval>>,
    tiles: Vec<PrimaryTile>,
    index: BTreeMap<(u32, u32, u32), usize>,
    word_count: usize,
}

impl PrimaryLayout {
    pub fn compile(widths: &[u32], counts: &[u32]) -> Result<Self> {
        if widths.len() != counts.len() || widths.len() > u32::MAX as usize {
            return Err(invalid("primary word/count directory mismatch"));
        }
        let word_count = widths
            .iter()
            .zip(counts)
            .try_fold(0usize, |sum, (&width, &count)| {
                (width as usize)
                    .checked_mul(count as usize)
                    .and_then(|n| sum.checked_add(n))
                    .ok_or_else(|| invalid("primary word count overflow"))
            })?;
        let word_intervals: Vec<_> = widths.iter().map(|&n| intervals(n)).collect();
        let mut tiles = Vec::new();
        for (component, (words, &count)) in word_intervals.iter().zip(counts).enumerate() {
            for word in words {
                for visit in intervals(count) {
                    let log = u32::from(word.log_size) + u32::from(visit.log_size);
                    if 1usize.checked_shl(log).is_none() {
                        return Err(invalid("primary tile size overflow"));
                    }
                    tiles.push(PrimaryTile {
                        component: component as u32,
                        word_start: word.start,
                        word_log: word.log_size,
                        visit_start: visit.start,
                        visit_log: visit.log_size,
                        source_offset: 0,
                    });
                }
            }
        }
        tiles.sort_unstable_by_key(|t| {
            (
                Reverse(t.word_log + t.visit_log),
                t.component,
                t.word_start,
                t.visit_start,
            )
        });
        let mut cursor = 0usize;
        let mut index = BTreeMap::new();
        for (i, tile) in tiles.iter_mut().enumerate() {
            let size = tile.words();
            if cursor % size != 0 {
                return Err(invalid("primary tile offset is not aligned"));
            }
            tile.source_offset = cursor;
            cursor = cursor
                .checked_add(size)
                .ok_or_else(|| invalid("primary tile offset overflow"))?;
            index.insert((tile.component, tile.word_start, tile.visit_start), i);
        }
        if cursor != word_count {
            return Err(invalid("primary tiles do not cover the compact witness"));
        }
        Ok(Self {
            widths: widths.to_vec(),
            counts: counts.to_vec(),
            word_intervals,
            tiles,
            index,
            word_count,
        })
    }

    pub(super) fn counts(&self) -> &[u32] {
        &self.counts
    }
    pub(super) fn widths(&self) -> &[u32] {
        &self.widths
    }
    pub fn tiles(&self) -> &[PrimaryTile] {
        &self.tiles
    }
    pub fn word_count(&self) -> usize {
        self.word_count
    }

    pub(super) fn validate_frames(&self, frames: &[Vec<Vec<u64>>]) -> Result<()> {
        if frames.len() != self.widths.len() {
            return Err(invalid("primary frame directory mismatch"));
        }
        for ((frames, &width), &count) in frames.iter().zip(&self.widths).zip(&self.counts) {
            if frames.len() != count as usize
                || frames.iter().any(|frame| frame.len() != width as usize)
            {
                return Err(invalid("primary local frame/count mismatch"));
            }
        }
        Ok(())
    }

    pub fn pack(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<u64>> {
        self.validate_frames(frames)?;
        let mut out = vec![0; self.word_count];
        for tile in &self.tiles {
            let visits = 1usize << tile.visit_log;
            for word in 0..1usize << tile.word_log {
                let destination = tile.source_offset + word * visits;
                for visit in 0..visits {
                    out[destination + visit] = frames[tile.component as usize]
                        [tile.visit_start as usize + visit][tile.word_start as usize + word];
                }
            }
        }
        Ok(out)
    }

    /// The aligned source base of one word over a canonical visit block.
    pub fn source_base(
        &self,
        component: u32,
        word: u32,
        visit_start: u32,
        visit_log: u8,
    ) -> Result<usize> {
        let words = self
            .word_intervals
            .get(component as usize)
            .ok_or_else(|| invalid("primary component out of bounds"))?;
        if word >= self.widths[component as usize] {
            return Err(invalid("primary word out of bounds"));
        }
        let word_block = words[words.partition_point(|block| block.start <= word) - 1];
        let tile = &self.tiles[*self
            .index
            .get(&(component, word_block.start, visit_start))
            .ok_or_else(|| invalid("primary visit block is not canonical"))?];
        if tile.visit_log != visit_log {
            return Err(invalid("primary visit block width mismatch"));
        }
        Ok(tile.source_offset + (((word - tile.word_start) as usize) << tile.visit_log))
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Description, detail)
}
