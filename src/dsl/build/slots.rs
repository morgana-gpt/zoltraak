//! Named communication endpoints are build metadata. The program decides
//! which resolved values to encode in its permutation tuples.
use super::Builder;
use crate::{Error, Result};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Send,
    Receive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Local(&'static str),
    /// Canonical component symbol (foo::ID) and its local slot name.
    Remote(&'static str, &'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::dsl) struct Request {
    slot: Slot,
    direction: Direction,
    widths: Vec<usize>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ResolvedSlot {
    pub component: usize,
    pub id: usize,
}

#[derive(Default)]
pub(in crate::dsl) struct Slots {
    pub linked: bool,
    pub requests: Vec<Request>,
    pub ids: Vec<ResolvedSlot>,
    pub bits: usize,
}

impl<C: super::Config> Builder<'_, C> {
    /// Declare a local endpoint or address a peer from the opposite direction.
    /// Payload widths use the same bit counts as component inputs. Repeated
    /// declarations in a loop share a slot. This never emits a matrix row.
    pub fn slot(&mut self, slot: Slot, direction: Direction, widths: &[usize]) -> ResolvedSlot {
        assert!(self.slots.linked, "named slots require a registry build");
        for &n in widths {
            super::check_width(n);
        }
        let index = self.slots.requests.len();
        self.slots.requests.push(Request {
            slot,
            direction,
            widths: widths.to_vec(),
        });
        self.slots.ids.get(index).copied().unwrap_or_default()
    }

    /// Minimum bits for the largest component-local ID in this program.
    /// Zero when every component has at most one slot.
    pub fn slot_bits(&self) -> usize {
        self.slots.bits
    }
}

pub(in crate::dsl) fn resolve(
    entries: &[(&'static str, Vec<Request>)],
) -> Result<(usize, Vec<Vec<ResolvedSlot>>)> {
    let mut table = HashMap::new();
    let mut max_count = 0usize;
    for (component, (owner, requests)) in entries.iter().enumerate() {
        let mut count = 0;
        for req in requests {
            if let Slot::Local(name) = req.slot {
                let (_, first) = table.entry((*owner, name)).or_insert_with(|| {
                    count += 1;
                    (
                        ResolvedSlot {
                            component,
                            id: count - 1,
                        },
                        req,
                    )
                });
                if *first != req {
                    return Err(Error::Description(format!(
                        "conflicting declarations of {owner}::{name}"
                    )));
                }
            }
        }
        max_count = max_count.max(count);
    }
    let bits = (usize::BITS - max_count.saturating_sub(1).leading_zeros()) as usize;
    let mut resolved = Vec::new();
    for (owner, requests) in entries {
        let mut ids = Vec::new();
        for req in requests {
            let (target, name) = match req.slot {
                Slot::Local(name) => (*owner, name),
                Slot::Remote(target, name) => (target, name),
            };
            let &(id, decl) = table.get(&(target, name)).ok_or_else(|| {
                Error::Description(format!(
                    "unknown slot {target}::{name} referenced by {owner}"
                ))
            })?;
            if matches!(req.slot, Slot::Remote(..))
                && (req.direction == decl.direction || req.widths != decl.widths)
            {
                return Err(Error::Description(format!(
                    "incompatible direction or payload for {target}::{name} referenced by {owner}"
                )));
            }
            ids.push(id);
        }
        resolved.push(ids);
    }
    Ok((bits, resolved))
}
