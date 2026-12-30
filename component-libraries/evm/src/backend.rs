//! Native backing storage for sequential WG1 effects.
use crate::{
    memory::Bank,
    storage::{ACCOUNT_DOMAIN, FRESH_DOMAIN, KIND_BITS, LocalCursor, SlotDomain},
};
use rcs::dsl::build::{U, state_extension};
use std::{collections::HashMap, sync::Arc};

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
    pub accessed: [u64; 3],
    pub parent_accessed: u64,
    pub child_accessed: u64,
    pub account: Address,
    pub caller: Address,
    pub value: Word,
    pub parent_memory: U<113>,
    pub child_memory: U<113>,
}

// Cells are copied before their first access, including their preceding
// timestamps. The serial coordinator keeps the trie and all final histories.
#[derive(Default)]
pub(crate) struct Recording {
    tx: u32,
    slots: HashMap<Key, Cell>,
    opened: Vec<Key>,
    ordered: crate::trie::ordered::Pending,
    code_origin: usize,
    prior_code: HashMap<(u32, u32), Cell>,
}

/// State belongs to a producer. Frame exit retains the backing arrays.
/// History boundaries reclaim the logical cells at the end of a transaction.
#[derive(Default)]
pub struct Coordinator {
    pub(crate) recording: Option<Box<Recording>>,
    pub(crate) code_origin: usize,
    pub(crate) prior_code: HashMap<(u32, u32), Cell>,
    pub(crate) prestate: Option<crate::trie::raw::Witness>,
    pub(crate) ordered: crate::trie::ordered::Pending,
    pub(crate) buffers: Vec<Vec<u8>>,
    pub(crate) trie: Vec<crate::trie::Proof>,
    pub(crate) trie_walk: crate::trie::proof::Walk,
    pub(crate) trie_slots: Option<Arc<HashMap<Key, Cell>>>,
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
    fn settled(&self) {
        assert!(self.frames.is_empty() && self.parents.is_empty());
        assert!(self.transient.is_empty() && self.journal.writes.is_empty());
    }

    /// Begin a signed transaction at the block runner's next component.
    /// The caller saves that component's inputs separately.
    pub fn begin_recording(&mut self) {
        self.settled();
        assert!(self.recording.is_none(), "already recording a transaction");
        self.images.begin_recording();
        self.recording = Some(Box::new(Recording {
            tx: self.tx,
            ordered: self.ordered.for_replay(),
            // Raw image zero is reserved once publication has started.
            code_origin: self.code_origin + self.code.len().saturating_sub(1),
            ..Default::default()
        }));
    }

    /// Finish immediately before the next call to next. Return independent
    /// state for replaying this transaction. Block settlement stays serial.
    pub fn finish_recording(&mut self) -> Self {
        self.settled();
        let mut r = *self.recording.take().expect("no transaction recording");
        // Progress and transaction environment words are opened by the
        // transaction itself, some before its begin hint.
        for key in r.opened {
            r.slots.remove(&key);
        }
        // Inputs are published consecutively. Copy just the new envelope,
        // retaining its absolute image number even after many transactions.
        let first = r.code_origin - self.code_origin;
        let end = self.code.len().saturating_sub(1);
        let buffers = self.buffers[first..end].to_vec();
        Self {
            tx: r.tx,
            slots: r.slots,
            ordered: r.ordered,
            code_origin: r.code_origin,
            prior_code: r.prior_code,
            buffers,
            images: self.images.finish_recording(),
            // begin resets the journal. Settlement cleared all local cells.
            ..Default::default()
        }
    }

    pub(crate) fn begin(&mut self, tx: u32) {
        assert!(self.tx < tx && tx < 1 << 24, "invalid transaction order");
        self.settled();
        self.journal.frontier = 0;
        self.tx = tx;
    }

    pub(crate) fn code_cell(&mut self, image: u32, index: u32) -> &mut Cell {
        let key = (image, index);
        let cell = if image as usize <= self.code_origin {
            self.prior_code
                .get_mut(&key)
                .expect("missing prior ROM word")
        } else {
            &mut self.code[image as usize - self.code_origin][index as usize]
        };
        if let Some(r) = &mut self.recording
            && image as usize <= r.code_origin
        {
            r.prior_code.entry(key).or_insert(*cell);
        }
        cell
    }

    pub(crate) fn open_slot(&mut self, key: Key, cell: Cell) {
        assert!(!key.transient());
        assert!(
            self.slots.insert(key, cell).is_none(),
            "duplicate persistent key"
        );
        if let Some(r) = &mut self.recording {
            r.opened.push(key);
        }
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

    // Consume the borrow here so a hit needs only one lookup and a miss
    // can still populate several account fields from the trie.
    #[inline]
    pub(crate) fn access_slot(&mut self, key: Key, visit: impl FnOnce(&mut Cell) -> Cell) -> Cell {
        if key.transient() {
            assert_eq!(key.domain & 0xff_ffff, self.tx);
            let cell = self.slots.entry(key).or_insert_with(|| {
                self.transient.push(key);
                Cell::default()
            });
            return visit(cell);
        }
        let cell = match self.slots.get_mut(&key) {
            Some(cell) => cell,
            None => {
                self.prestate
                    .as_mut()
                    .expect("undeclared persistent key")
                    .open(key, &mut self.slots);
                self.slots.get_mut(&key).expect("undeclared persistent key")
            }
        };
        // The high 24 bits identify the last transaction to advance the
        // slot. Before begin, the current ID still names the preceding
        // transaction, so a matching timestamp cannot yet skip capture.
        if let Some(r) = &mut self.recording
            && (r.tx == self.tx || cell.time >> 40 != u64::from(self.tx))
        {
            r.slots.entry(key).or_insert(*cell);
        }
        visit(cell)
    }

    // Only the detached state-root walk shares final cells. Execution and
    // transaction replay keep their ordinary mutable histories.
    pub(crate) fn final_slots(&self) -> &HashMap<Key, Cell> {
        self.trie_slots.as_deref().unwrap_or(&self.slots)
    }

    /// A read-only view for the host after settlement.
    pub fn storage(&self, account: Address, slot: Word) -> Option<Word> {
        let marker = Key {
            domain: ACCOUNT_DOMAIN,
            account: account.words(),
            slot: [4, 0, 0, 0],
        };
        let slots = self.final_slots();
        let fresh = slots.get(&marker).is_some_and(|x| x.word[0] != 0);
        slots
            .get(&Key {
                domain: if fresh { FRESH_DOMAIN } else { 0 },
                account: account.words(),
                slot,
            })
            .map(|c| c.word)
    }
}
