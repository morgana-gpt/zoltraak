//! Count dependencies in the finalized permutation maps. This diagnostic
//! runs on request, or just before a WG2-only key releases the entries.
use super::{ComponentStats, Protocol};
use crate::{
    Result,
    protocol::{Channel, Component, Entry},
};
use std::collections::HashMap;

/// Per invocation of a physical component. A reference is one nonzero
/// binary coefficient, after combining contributions to the same output bit.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "generated-vspark", derive(serde::Deserialize))]
pub struct ChannelStats {
    /// Distinct witness bits on the left and right, respectively.
    pub send_bits: usize,
    pub receive_bits: usize,
    /// Union of both sides, counting a source once regardless of fan-out.
    pub channel_bits: usize,
    /// Aligned 64-bit witness words containing at least one such bit.
    pub channel_words: usize,
    /// Witness bits used by at least two output bits.
    pub reused_bits: usize,
    /// Channel sources also used directly by ordinary A/B/C gate maps.
    /// Custom Mul256 and Keccak calls have no such maps.
    pub shared_gate_bits: usize,
    pub references: usize,
    /// Channel output bits with at least one witness source.
    pub variable_bits: usize,
    /// Of those output bits, how many combine two or more sources.
    pub mixed_bits: usize,
}

// Keep diagnostic failures observable when queried, even after dropping the entries.
pub(in crate::protocol) type ChannelSummary = std::result::Result<Vec<ChannelStats>, &'static str>;

impl Protocol {
    /// Channel usage in component ID order. Multiply by verified execution
    /// counts to measure a workload. WG2-only keys retain just this summary.
    pub fn channel_stats(&self) -> Result<Vec<ChannelStats>> {
        if let Some(summary) = &self.wg2_only {
            return summary.clone().map_err(crate::Error::Statement);
        }
        let program = self.program();
        count(
            &self.program_stats()?.components,
            &program.components,
            &program.tensor,
        )
        .map_err(crate::Error::Statement)
    }
}

pub(in crate::protocol) fn count(
    sizes: &[ComponentStats],
    components: &[Component],
    entries: &[Entry],
) -> ChannelSummary {
    if sizes.len() != components.len() {
        return Err("component sizes");
    }
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const GATE: u8 = 4;
    const REUSED: u8 = 8;
    const PORT: u8 = LEFT | RIGHT;
    let mut result = vec![ChannelStats::default(); sizes.len()];
    let mut flags: Vec<_> = sizes.iter().map(|s| vec![0u8; s.witness_bits]).collect();
    let mut outputs = HashMap::new();
    for e in entries {
        let Some(column) = e.column else { continue };
        if e.coefficient == [0, 0] {
            continue;
        }
        let id = e.component as usize;
        let source = flags
            .get_mut(id)
            .and_then(|columns| columns.get_mut(column as usize))
            .ok_or("channel witness coordinate")?;
        let side = match e.channel {
            Channel::Left => LEFT,
            Channel::Right => RIGHT,
            _ => {
                *source |= GATE;
                continue;
            }
        };
        // A tuple entry maps one witness bit to a mask in one 64-bit
        // output word. Constants have no source and were skipped above.
        let [mask, high] = e.coefficient;
        if high != 0 {
            return Err("channel coefficient width");
        }
        let n = mask.count_ones() as usize;
        if *source & PORT != 0 || n > 1 {
            *source |= REUSED;
        }
        *source |= side;
        result[id].references += n;
        // Track the set of variable and mixed positions in each word.
        // A third source for an already mixed bit adds only a reference.
        let (seen, mixed) = outputs.entry((id, side, e.row)).or_insert((0u64, 0u64));
        *mixed |= *seen & mask;
        *seen |= mask;
    }
    for ((id, _, _), (seen, mixed)) in outputs {
        result[id].variable_bits += seen.count_ones() as usize;
        result[id].mixed_bits += mixed.count_ones() as usize;
    }
    for ((r, c), sources) in result.iter_mut().zip(components).zip(flags) {
        if let Some(kind) = c.custom {
            // Fixed right port. Only full input and output lanes travel.
            // The Keccak midpoint is committed but never sent on this port.
            let words = kind.frame_words();
            let bits = words * 64;
            *r = ChannelStats {
                receive_bits: bits,
                channel_bits: bits,
                channel_words: words,
                references: bits,
                variable_bits: bits,
                ..Default::default()
            };
            continue;
        }
        for word in sources.chunks(64) {
            r.channel_words += usize::from(word.iter().any(|&f| f & PORT != 0));
            for &f in word.iter().filter(|&&f| f & PORT != 0) {
                r.channel_bits += 1;
                r.send_bits += usize::from(f & LEFT != 0);
                r.receive_bits += usize::from(f & RIGHT != 0);
                r.shared_gate_bits += usize::from(f & GATE != 0);
                r.reused_bits += usize::from(f & REUSED != 0);
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_sources_and_mixed_destinations_are_counted_once() {
        let size = ComponentStats {
            witness_bits: 66,
            ..Default::default()
        };
        let component = Component {
            custom: None,
            slots: [1, 1],
        };
        let term = |channel, row, column, mask| Entry {
            channel,
            row,
            column,
            coefficient: [mask, 0],
            component: 0,
        };
        let entries = [
            // Three inputs contribute to bit 0. The first also fills bit 1.
            term(Channel::Left, 0, Some(0), 3),
            term(Channel::Left, 0, Some(1), 1),
            term(Channel::Left, 0, Some(2), 1),
            term(Channel::Left, 0, None, 5),
            term(Channel::Left, 1, Some(64), 0),
            // A row number on the other side is an independent output.
            term(Channel::Right, 0, Some(1), 1),
            term(Channel::Right, 1, Some(65), 1),
            term(Channel::BitA, 0, Some(0), 1),
            term(Channel::BitB, 0, Some(0), 1),
            term(Channel::A, 0, Some(64), 1),
        ];
        let channels = count(&[size], &[component], &entries).unwrap();
        assert_eq!(
            channels,
            [ChannelStats {
                send_bits: 3,
                receive_bits: 2,
                channel_bits: 4,
                channel_words: 2,
                reused_bits: 2,
                shared_gate_bits: 1,
                references: 6,
                variable_bits: 4,
                mixed_bits: 1,
            }]
        );
    }

    #[test]
    fn fixed_ports_skip_tags_and_private_midpoints() {
        use crate::CustomComponent::{Keccak, Mul256};
        for (kind, words, witness_bits) in [(Mul256, 16, 1024), (Keccak, 50, 4800)] {
            let component = Component {
                custom: Some(kind),
                slots: [0, 1],
            };
            let size = ComponentStats {
                witness_bits,
                ..Default::default()
            };
            let result = count(&[size], &[component], &[]).unwrap();
            assert_eq!(
                result,
                [ChannelStats {
                    receive_bits: 64 * words,
                    channel_bits: 64 * words,
                    channel_words: words,
                    variable_bits: 64 * words,
                    references: 64 * words,
                    ..Default::default()
                }]
            );
        }
    }
}
