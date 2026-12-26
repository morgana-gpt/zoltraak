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
    /// Known extension in the original trie. The unchanged branch below
    /// it need not be opened when every requested key diverges above it.
    Extension {
        path: Word,
        end: u8,
        child: Word,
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
        Table::Account => 1 << 24,
        Table::Fresh => 2 << 24,
        Table::Storage => 0,
        Table::Transient => unreachable!(),
    }])
}

impl Proof {
    /// Seed native storage once before execution. The circuit opens and
    /// closes those histories together in the corresponding terminal.
    pub fn seed(self, s: &mut Coordinator) {
        assert!(s.trie.is_empty());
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
            s.final_slots()[&Key::new(domain(table), address, U::from_words(key))].word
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
            Self::Split { children, .. } => enough_children(s, owner, children, 1),
            _ => [true; 2],
        }
    }
}

// Presence needs one occupied child, a real branch needs two. Once
// both sides reach the threshold, later siblings cannot change either bit.
// The caller still schedules every child, including empty ones, in order.
fn enough_children(
    state: &Coordinator,
    owner: Address,
    children: &[Proof; 16],
    minimum: u8,
) -> [bool; 2] {
    let mut count = [0u8; 2];
    for child in children {
        let [old, new] = child.occupied(state, owner);
        count[0] += u8::from(old);
        count[1] += u8::from(new);
        if count[0] >= minimum && count[1] >= minimum {
            return [true; 2];
        }
    }
    count.map(|n| n >= minimum)
}

// Only prepare_state can arm a split. A nested proof or a manually
// seeded proof can have the same stack length, so length alone is not a cut.
#[derive(Default)]
pub(crate) enum Walk {
    #[default]
    Serial,
    Prepared,
    Expanded,
    FirstChild,
    Detached {
        kinds: [u8; 16],
        next: u8,
    },
}

impl Proof {
    fn kind(&self) -> u8 {
        match self {
            Self::Empty | Self::Opaque { .. } => 0,
            Self::Storage { .. } | Self::Fresh { .. } => 1,
            Self::Reset { .. } => unreachable!("reset only at storage root"),
            Self::Account { .. } => 2,
            Self::Sibling { .. } => 3,
            Self::Split { .. } => 4,
            Self::Extension { .. } => 5,
        }
    }
}

impl Coordinator {
    /// True only at the first child call of the prepared state-root fork,
    /// after its kind was selected and before its proof was consumed.
    pub fn trie_ready(&self) -> bool {
        matches!(self.trie_walk, Walk::FirstChild)
            && self.trie.len() == 16
            && self.trie_slots.is_none()
            && self.prestate.is_none()
            && self.recording.is_none()
            && self.frames.is_empty()
            && self.parents.is_empty()
            && self.transient.is_empty()
            && self.journal.writes.is_empty()
    }

    /// Detach the sixteen visits in nibble order with their kind advice.
    /// The caller must run each generated visit and return its result at
    /// the corresponding parent call. This is a terminal, read-only walk.
    /// The parent still emits the remaining fifteen kind observations.
    pub fn take_trie_children(&mut self) -> Option<[(u8, Self); 16]> {
        if !self.trie_ready() {
            return None;
        }
        let slots = std::sync::Arc::new(std::mem::take(&mut self.slots));
        let mut kinds = [0; 16];
        let children = std::array::from_fn(|i| {
            let proof = self.trie.pop().unwrap();
            kinds[i] = proof.kind();
            let child = Self {
                tx: self.tx,
                trie: vec![proof],
                trie_slots: Some(slots.clone()),
                ..Default::default()
            };
            (kinds[i], child)
        });
        self.trie_slots = Some(slots);
        self.trie_walk = Walk::Detached { kinds, next: 1 };
        Some(children)
    }

    /// This coordinator has consumed its own proof stack and kind advice.
    /// The caller checks each detached child separately.
    pub fn trie_complete(&self) -> bool {
        self.prestate.is_none()
            && self.trie.is_empty()
            && matches!(
                self.trie_walk,
                Walk::Serial | Walk::Detached { next: 16, .. }
            )
    }
}

fn pop(s: &mut impl EvmState) -> Proof {
    let state = s.evm();
    state.trie_walk = Walk::Serial;
    state.trie.pop().expect("missing trie node")
}

#[advice(ordered)]
pub fn kind<S: EvmState>(s: &mut S) -> U<3> {
    let state = s.evm();
    let kind = if let Walk::Detached { kinds, next } = &mut state.trie_walk {
        let kind = kinds[*next as usize];
        *next += 1;
        kind
    } else {
        if matches!(state.trie_walk, Walk::Expanded) {
            state.trie_walk = Walk::FirstChild;
        }
        state.trie.last().unwrap().kind()
    };
    U::from_words([kind.into()])
}

#[advice(ordered)]
pub fn fork<S: EvmState>(s: &mut S, owner: Address) -> (U<256>, U<7>, U<1>, U<1>) {
    let root = matches!(s.evm().trie_walk, Walk::Prepared)
        && s.evm().trie.len() == 1
        && owner.words() == [0; 3];
    let Proof::Split {
        path,
        depth,
        children,
    } = pop(s)
    else {
        unreachable!()
    };
    let real = enough_children(s.evm(), owner, &children, 2);
    s.evm().trie.extend((*children).into_iter().rev());
    if root {
        s.evm().trie_walk = Walk::Expanded;
    }
    let [old, new] = real.map(|on| U::from_words([u64::from(on)]));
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

#[advice(ordered)]
pub fn extension<S: EvmState>(s: &mut S) -> (U<256>, U<7>, U<256>) {
    let Proof::Extension { path, end, child } = pop(s) else {
        unreachable!()
    };
    (
        U::from_words(path),
        U::from_words([end as u64]),
        U::from_words(child),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trie::{prepare_state, raw::Witness};

    fn word(n: u64) -> U<256> {
        U::from_words([n, 0, 0, 0])
    }

    fn prepared() -> Coordinator {
        let mut state = Coordinator {
            prestate: Some(Witness::new(keccak256::hash(&[0x80]), vec![])),
            ..Default::default()
        };
        // The serial pass owns all final slots, including fields that were
        // opened implicitly. Force nested account and storage splits.
        state.begin_recording();
        state.begin(4);
        let mut time = 4 << 40;
        for id in 1..=17 {
            let owner = U::from_words([id, 0, 0]);
            let mut set = |table, slot, value| {
                let key = Key::new(domain(table), owner, word(slot));
                time += 1;
                state.access_slot(key, |cell| cell.replace(time, word(value).words()));
            };
            set(Table::Account, 0, 1);
            set(Table::Account, 1, id);
            set(Table::Storage, 1, id + 10);
            set(Table::Storage, 2, id + 20);
            if id % 2 == 0 {
                set(Table::Account, 4, 4);
                set(Table::Fresh, 1, id + 30);
                set(Table::Fresh, 2, id + 40);
            }
        }
        let replay = state.finish_recording();
        assert!(replay.trie_slots.is_none());
        assert!(state.take_trie_children().is_none());
        prepare_state(&mut state);
        assert!(!state.trie_complete());
        assert!(state.take_trie_children().is_none());
        assert_eq!(kind(&mut state).words(), [4]);
        state
    }

    fn compare_visit(a: &mut Coordinator, b: &mut Coordinator, table: Table, owner: Address) {
        let next = kind(a);
        assert_eq!(next, kind(b));
        assert!(!b.trie_ready(), "child attempted a nested split");
        match next.words()[0] {
            0 => assert_eq!(kept(a), kept(b)),
            1 => {
                let fields = slot(a);
                assert_eq!(fields, slot(b));
                let close =
                    |s: &mut Coordinator| hints::close_slot(s, domain(table), owner, fields.0);
                assert_eq!(close(a), close(b));
            }
            2 => {
                let fields = account(a);
                assert_eq!(fields, account(b));
                for i in 0..5 {
                    let close = |s: &mut Coordinator| {
                        hints::close_slot(s, domain(Table::Account), fields.0, word(i))
                    };
                    assert_eq!(close(a), close(b));
                }
                compare_visit(a, b, Table::Storage, fields.0);
                compare_visit(a, b, Table::Fresh, fields.0);
            }
            3 => assert_eq!(sibling(a), sibling(b)),
            4 => {
                assert_eq!(fork(a, owner), fork(b, owner));
                for _ in 0..16 {
                    compare_visit(a, b, table, owner);
                }
            }
            5 => assert_eq!(extension(a), extension(b)),
            _ => unreachable!(),
        }
    }

    #[test]
    fn detached_visits_match_serial_advice_and_final_slots() {
        let (mut serial, mut parent) = (prepared(), prepared());
        let root = U::from_words([0; 3]);
        assert_eq!(fork(&mut serial, root), fork(&mut parent, root));
        assert!(parent.take_trie_children().is_none(), "before kind zero");
        let first = kind(&mut parent);
        assert!(parent.trie_ready());
        let children = parent.take_trie_children().unwrap();
        assert!(parent.take_trie_children().is_none());
        assert!(parent.slots.is_empty());
        for (i, (tag, mut child)) in children.into_iter().enumerate() {
            assert!(!child.trie_complete());
            assert!(!parent.trie_complete());
            let seen = if i == 0 { first } else { kind(&mut parent) };
            assert_eq!(seen.words(), [u64::from(tag)]);
            assert_eq!(child.trie.last().unwrap().kind(), tag);
            assert!(std::sync::Arc::ptr_eq(
                child.trie_slots.as_ref().unwrap(),
                parent.trie_slots.as_ref().unwrap()
            ));
            compare_visit(&mut serial, &mut child, Table::Account, root);
            assert!(child.trie_complete());
        }
        assert!(serial.trie_complete());
        assert!(parent.trie_complete());
        assert_eq!(
            parent.storage(U::from_words([1, 0, 0]), word(1).words()),
            Some(word(11).words())
        );
        assert_eq!(
            parent.storage(U::from_words([2, 0, 0]), word(1).words()),
            Some(word(32).words())
        );
        assert_eq!(parent.final_slots(), serial.final_slots());
    }

    #[test]
    fn empty_opaque_and_single_account_roots_stay_serial() {
        let empty = keccak256::hash(&[0x80]);
        let raw = |root| Coordinator {
            prestate: Some(Witness::new(root, vec![])),
            ..Default::default()
        };
        for (root, len) in [(empty, 0), ([7; 32], 32)] {
            let mut state = raw(root);
            prepare_state(&mut state);
            assert_eq!(kind(&mut state).words(), [0]);
            assert!(state.take_trie_children().is_none());
            assert_eq!(kept(&mut state).0.words(), [len]);
            assert!(state.trie_complete());
        }

        // An absent zero-address account has no old trie. The fresh trie
        // then reaches a fork with exactly the same owner and stack length
        // as a state-root fork, but must remain local to the account.
        let mut state = raw(empty);
        let zero = U::from_words([0; 3]);
        for i in 1..=2 {
            let key = Key::new(domain(Table::Fresh), zero, word(i));
            state.access_slot(key, |cell| *cell);
        }
        prepare_state(&mut state);
        assert_eq!(kind(&mut state).words(), [2]);
        let (address, exists, ..) = account(&mut state);
        assert_eq!((address, exists), (zero, word(0)));
        assert_eq!(kind(&mut state).words(), [0]);
        assert_eq!(kept(&mut state).0.words(), [0]);
        assert_eq!(kind(&mut state).words(), [4]);
        assert_eq!(state.trie.len(), 1);
        let _ = fork(&mut state, zero);
        for _ in 0..16 {
            let tag = kind(&mut state).words()[0];
            assert!(state.take_trie_children().is_none());
            match tag {
                0 => {
                    kept(&mut state);
                }
                1 => {
                    slot(&mut state);
                }
                _ => unreachable!(),
            }
        }
        assert!(state.trie_complete());
    }

    #[test]
    fn a_stack_of_sixteen_is_insufficient_without_raw_preparation() {
        let mut state = Coordinator::default();
        Proof::Split {
            path: [0; 4],
            depth: 0,
            children: Box::new(std::array::from_fn(|i| Proof::Opaque {
                len: 32,
                bytes: [i as u64; 4],
            })),
        }
        .seed(&mut state);
        let _ = fork(&mut state, U::from_words([0; 3]));
        assert_eq!(kind(&mut state).words(), [0]);
        assert_eq!(state.trie.len(), 16);
        assert!(state.take_trie_children().is_none());
        for i in 0..16 {
            assert_eq!(kept(&mut state).1.words(), [i; 4]);
        }
        assert!(state.trie_complete());
    }
}
