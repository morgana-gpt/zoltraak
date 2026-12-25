//! Native backing storage for sequential WG1 effects.
use crate::{
    memory::Bank,
    storage::{ACCOUNT_DOMAIN, FRESH_DOMAIN, KIND_BITS, LocalCursor, SlotDomain},
};
use rcs::dsl::build::{U, state_extension};
use std::collections::HashMap;

pub type Word = [u64; 4];
pub type Address = U<160>;

/// Forward this capability from a larger application's WG1 state.
#[state_extension]
pub trait EvmState {
    fn evm(&mut self) -> &mut Coordinator;
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub time: u64,
    pub word: Word,
}

impl Cell {
    pub(crate) fn touch(&mut self, time: u64, born: u64) -> Self {
        let value = if self.time < born { [0; 4] } else { self.word };
        self.replace(time, value)
    }

    #[inline]
    pub fn replace(&mut self, time: u64, word: Word) -> Self {
        assert!(self.time < time, "non-increasing cell timestamp");
        std::mem::replace(self, Self { time, word })
    }
}

/// The same row is used for all sparse tables. Persistent domains are
/// block-wide. Transient domains carry their nonzero transaction ordinal.
#[derive(Debug, Clone, Copy, Hash, Eq, PartialEq)]
pub(crate) struct Key {
    pub domain: u32,
    pub account: [u64; 3],
    pub slot: Word,
}
impl Key {
    pub fn new(domain: SlotDomain, account: Address, slot: U<256>) -> Self {
        Self {
            domain: domain.words()[0] as u32,
            account: account.words(),
            slot: slot.words(),
        }
    }
    pub fn transient(self) -> bool {
        self.domain & 0xff_ffff != 0
    }

    // Little-endian sort key, including a high bit for a nonempty cursor.
    pub fn cursor(self) -> LocalCursor {
        let [a, b, c] = self.account;
        let [d, e, f, g] = self.slot;
        U::from_words([
            d,
            e,
            f,
            g,
            a,
            b,
            c | (((1 << KIND_BITS) | u64::from(self.domain >> 24)) << 32),
        ])
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Write {
    pub at: u64,
    pub key: Key,
    pub old: Word,
}

#[derive(Default)]
pub(crate) struct Journal {
    pub frontier: u64,
    pub writes: Vec<Write>,
}
impl Journal {
    pub fn head(&self) -> u64 {
        self.writes.last().map_or(0, |w| w.at)
    }
    pub fn advance(&mut self, time: u64) -> (U<40>, U<40>) {
        assert!(self.frontier < time);
        let previous = std::mem::replace(&mut self.frontier, time);
        (U::from_words([previous]), U::from_words([self.head()]))
    }
}

/// Depth is zero based. The dense address is depth | bank | word index
/// from most to least significant. Stacks use only the bottom 1024 indices.
#[derive(Default)]
pub(crate) struct Level {
    pub stack: Vec<Cell>,
    pub ram: Vec<Cell>,
}

#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub born: u64,
    pub accessed: u64,
    pub account: Address,
    pub caller: Address,
    pub value: Word,
    pub parent_memory: U<113>,
    pub child_memory: U<113>,
}

/// State belongs to a producer. Frame exit retains the backing arrays.
/// History boundaries reclaim the logical cells at the end of a transaction.
#[derive(Default)]
pub struct Coordinator {
    pub(crate) prestate: Option<crate::trie::raw::Witness>,
    pub(crate) ordered: crate::trie::ordered::Pending,
    pub(crate) buffers: Vec<Vec<u8>>,
    pub(crate) trie: Vec<crate::trie::Proof>,
    pub(crate) tx: u32,
    pub(crate) levels: Vec<Level>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) parents: Vec<([u64; 4], U<54>)>,
    pub(crate) code: Vec<Vec<Cell>>,
    pub(crate) images: crate::code::history::Images,
    pub(crate) slots: HashMap<Key, Cell>,
    pub(crate) transient: Vec<Key>,
    pub(crate) journal: Journal,
}

impl EvmState for Coordinator {
    fn evm(&mut self) -> &mut Self {
        self
    }
}

impl Coordinator {
    pub(crate) fn begin(&mut self, tx: u32) {
        assert!(self.tx < tx && tx < 1 << 24, "invalid transaction order");
        assert!(self.frames.is_empty() && self.parents.is_empty());
        assert!(self.transient.is_empty() && self.journal.writes.is_empty());
        self.journal.frontier = 0;
        self.tx = tx;
    }

    #[inline]
    pub(crate) fn scratch(&mut self, address: u32) -> &mut Cell {
        let (depth, bank, index) = Bank::unpack(address);
        let level = &mut self.levels[depth];
        let cells = match bank {
            Bank::Stack => {
                assert!(index < 1024, "stack overflow");
                &mut level.stack
            }
            Bank::Ram => &mut level.ram,
        };
        if index >= cells.len() {
            cells.resize(index + 1, Cell::default());
        }
        &mut cells[index]
    }

    #[inline]
    pub(crate) fn slot(&mut self, key: Key) -> &mut Cell {
        if key.transient() {
            assert_eq!(key.domain & 0xff_ffff, self.tx);
            self.slots.entry(key).or_insert_with(|| {
                self.transient.push(key);
                Cell::default()
            })
        } else {
            if let Some(witness) = &mut self.prestate
                && !self.slots.contains_key(&key)
            {
                witness.open(key, &mut self.slots);
            }
            self.slots.get_mut(&key).expect("undeclared persistent key")
        }
    }

    /// A read-only view for the host after settlement.
    pub fn storage(&self, account: Address, slot: Word) -> Option<Word> {
        let marker = Key {
            domain: ACCOUNT_DOMAIN,
            account: account.words(),
            slot: [4, 0, 0, 0],
        };
        let fresh = self.slots.get(&marker).is_some_and(|x| x.word[0] != 0);
        self.slots
            .get(&Key {
                domain: if fresh { FRESH_DOMAIN } else { 0 },
                account: account.words(),
                slot,
            })
            .map(|c| c.word)
    }
}
