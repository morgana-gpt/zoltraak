//! Structured sparse advice. Only WG1 uses these values. The walk checks
//! each split and binds every revealed value to its actual slot history.
use super::*;
use crate::{Address, Coordinator, EvmState, Word, backend::Key, hints};

#[derive(Clone, Copy, Default)]
pub struct Account {
    pub nonce: u64,
    pub balance: Word,
    pub code_hash: Word,
}

impl Account {
    pub(super) fn fields(self, exists: bool) -> [Word; 4] {
        [
            [exists as u64, 0, 0, 0],
            [self.nonce, 0, 0, 0],
            self.balance,
            self.code_hash,
        ]
    }
}

/// Paths and EVM words use little-endian limbs. Inline RLP and opaque
/// child hashes use serialized byte order (first byte low).
#[derive(Default)]
pub enum Proof {
    #[default]
    Empty,
    Opaque {
        len: u8,
        bytes: Word,
    },
    /// Same leaf on both sides, revealed when its compressed path changes.
    Sibling {
        path: Word,
        payload: Vec<u8>,
    },
    /// Untouched branch behind a pre-state extension. The first depth
    /// nibbles of path locate the child on both sides.
    Extension {
        path: Word,
        depth: u8,
        len: u8,
        bytes: Word,
    },
    /// Use the first depth nibbles of path as the common prefix.
    Split {
        path: Word,
        depth: u8,
        children: Box<[Proof; 16]>,
    },
    Account {
        address: Address,
        initial: Option<Account>,
        storage: Box<Proof>,
    },
    /// Use at the storage root when the newly created namespace has accesses.
    Reset {
        original: Box<Proof>,
        fresh: Box<Proof>,
    },
    Fresh {
        slot: Word,
    },
    Storage {
        slot: Word,
        initial: Word,
    },
}

fn domain(table: Table) -> crate::storage::SlotDomain {
    U::from_words([match table {
        Table::Account => crate::storage::ACCOUNT_DOMAIN.into(),
        Table::Fresh => crate::storage::FRESH_DOMAIN.into(),
        Table::Storage => 0,
        Table::Transient => unreachable!(),
    }])
}

impl Proof {
    /// Seed native storage once before execution. The circuit opens and
    /// closes those histories together in the corresponding terminal.
    pub fn seed(self, s: &mut Coordinator) {
        assert!(s.trie.is_empty() && s.prestate.is_none());
        self.open(s, U::from_words([0; 3]));
        s.trie.push(self);
    }
    fn open(&self, s: &mut Coordinator, owner: Address) {
        match self {
            Self::Split { children, .. } => {
                for child in &**children {
                    child.open(s, owner);
                }
            }
            Self::Account {
                address,
                initial,
                storage,
            } => {
                let fields = initial.unwrap_or_default().fields(initial.is_some());
                for (i, value) in fields.into_iter().enumerate() {
                    let slot = U::from_words([i as u64, 0, 0, 0]);
                    hints::open_slot(
                        s,
                        domain(Table::Account),
                        *address,
                        slot,
                        U::from_words(value),
                    );
                }
                hints::open_slot(
                    s,
                    domain(Table::Account),
                    *address,
                    U::from_words([4, 0, 0, 0]),
                    U::from_words([0; 4]),
                );
                storage.open(s, *address);
            }
            Self::Reset { original, fresh } => {
                original.open(s, owner);
                fresh.open(s, owner);
            }
            Self::Fresh { slot } => hints::open_slot(
                s,
                domain(Table::Fresh),
                owner,
                U::from_words(*slot),
                U::from_words([0; 4]),
            ),
            Self::Storage { slot, initial } => hints::open_slot(
                s,
                domain(Table::Storage),
                owner,
                U::from_words(*slot),
                U::from_words(*initial),
            ),
            _ => (),
        }
    }
    pub(super) fn occupied(&self, s: &Coordinator, owner: Address) -> [bool; 2] {
        let final_word = |table, address, key| {
            s.slots[&Key::new(domain(table), address, U::from_words(key))].word
        };
        match self {
            Self::Empty => [false; 2],
            Self::Account {
                address, initial, ..
            } => [
                initial.is_some(),
                final_word(Table::Account, *address, [0; 4])[0] != 0,
            ],
            Self::Fresh { slot } => [false, final_word(Table::Fresh, owner, *slot) != [0; 4]],
            Self::Storage { slot, initial } => [
                *initial != [0; 4],
                final_word(Table::Storage, owner, *slot) != [0; 4],
            ],
            Self::Split { children, .. } => children.iter().fold([false; 2], |[x, y], child| {
                let [u, v] = child.occupied(s, owner);
                [x || u, y || v]
            }),
            _ => [true; 2],
        }
    }
}

fn pop(s: &mut impl EvmState) -> Proof {
    s.evm().trie.pop().expect("missing trie node")
}

#[advice(ordered)]
pub fn kind<S: EvmState>(s: &mut S) -> U<3> {
    let state = s.evm();
    if let Some(raw) = state.prestate.take() {
        assert!(state.trie.is_empty());
        state.trie.push(raw.finish(state));
    }
    U::from_words([match state.trie.last().unwrap() {
        Proof::Empty | Proof::Opaque { .. } => 0,
        Proof::Storage { .. } | Proof::Fresh { .. } => 1,
        Proof::Reset { .. } => unreachable!("reset only at storage root"),
        Proof::Account { .. } => 2,
        Proof::Sibling { .. } => 3,
        Proof::Split { .. } => 4,
        Proof::Extension { .. } => 5,
    }])
}

#[advice(ordered)]
pub fn extension<S: EvmState>(s: &mut S) -> (U<256>, U<7>, U<6>, U<256>) {
    let Proof::Extension {
        path,
        depth,
        len,
        bytes,
    } = pop(s)
    else {
        unreachable!()
    };
    (
        U::from_words(path),
        U::from_words([depth as u64]),
        U::from_words([len as u64]),
        U::from_words(bytes),
    )
}

#[advice(ordered)]
pub fn fork<S: EvmState>(s: &mut S, owner: Address) -> (U<256>, U<7>, U<1>, U<1>) {
    let Proof::Split {
        path,
        depth,
        children,
    } = pop(s)
    else {
        unreachable!()
    };
    let mut count = [0; 2];
    for child in &*children {
        let occupied = child.occupied(s.evm(), owner);
        for j in 0..2 {
            count[j] += occupied[j] as usize;
        }
    }
    s.evm().trie.extend((*children).into_iter().rev());
    let [old, new] = count.map(|n| U::from_words([(n >= 2) as u64]));
    (U::from_words(path), U::from_words([depth as u64]), old, new)
}

#[advice(ordered)]
pub fn kept<S: EvmState>(s: &mut S) -> (U<6>, U<256>) {
    let (n, bytes) = match pop(s) {
        Proof::Empty => (0, [0; 4]),
        Proof::Opaque { len, bytes } => (len, bytes),
        _ => unreachable!(),
    };
    (U::from_words([n as u64]), U::from_words(bytes))
}

#[advice(ordered)]
pub fn slot<S: EvmState>(s: &mut S) -> (U<256>, U<256>) {
    let (slot, initial) = match pop(s) {
        Proof::Storage { slot, initial } => (slot, initial),
        Proof::Fresh { slot } => (slot, [0; 4]),
        _ => unreachable!(),
    };
    (U::from_words(slot), U::from_words(initial))
}

#[advice(ordered)]
pub fn account<S: EvmState>(s: &mut S) -> (Address, U<256>, U<256>, U<256>, U<256>) {
    let Proof::Account {
        address,
        initial,
        storage,
    } = pop(s)
    else {
        unreachable!()
    };
    let (old, fresh) = match *storage {
        Proof::Reset { original, fresh } => (*original, *fresh),
        original => (original, Proof::Empty),
    };
    s.evm().trie.extend([fresh, old]);
    let [exists, nonce, balance, code] = initial
        .unwrap_or_default()
        .fields(initial.is_some())
        .map(U::from_words);
    (address, exists, nonce, balance, code)
}

#[advice(ordered)]
pub fn sibling<S: EvmState>(s: &mut S) -> (U<256>, U<1024>, u8) {
    let Proof::Sibling { path, payload } = pop(s) else {
        unreachable!()
    };
    let mut words = [0; 16];
    for (i, x) in payload.iter().enumerate() {
        words[i / 8] |= (*x as u64) << (8 * (i % 8));
    }
    (
        U::from_words(path),
        U::from_words(words),
        payload.len() as u8,
    )
}
