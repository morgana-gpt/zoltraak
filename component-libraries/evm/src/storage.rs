//! One sparse map and one undo order across all address spaces.
use crate::{Bits, Context, Wire, channels::Channel, hints, workers};
use rcs::dsl::build::{
    Builder, Config, Lanes, U,
    helpers::{
        assert_equal, assert_le, assert_lt, checked_narrow, equals, is_zero, overflowing_add,
        select, zero,
    },
    id,
    primitives::*,
};

// The low 24 bits are the transaction ordinal. Zero selects the block-wide
// tables. All local keys share the same sorted boundary and undo log.
pub(crate) const KIND_BITS: usize = 3;
const FRESH_BIT: usize = 25;
pub(crate) const ACCOUNT_DOMAIN: u32 = 1 << 24;
pub(crate) const FRESH_DOMAIN: u32 = 1 << FRESH_BIT;
pub(crate) const DOMAIN_BITS: usize = 24 + KIND_BITS;
pub(crate) const CURSOR_BITS: usize = 1 + KIND_BITS + 160 + 256;
pub(crate) type SlotDomain = U<DOMAIN_BITS>;
pub(crate) type LocalCursor = U<CURSOR_BITS>;

#[repr(u8)]
pub(crate) enum Local {
    Transient = 0,
    WarmAccount = 1,
    Written = 2,
    Original = 3,
    WarmSlot = 4,
    Refund = 5,
    Log = 6,
    Deleted = 7,
}

impl Local {
    pub(crate) fn domain(self, b: &mut Builder<impl Config>, tx: Wire) -> Wire {
        let kind = b.constant(KIND_BITS, &[self as u64]);
        b.apply(join, (tx, kind))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Storage,
    Account,
    Transient,
    /// Physical namespace for the storage walker after a committed reset.
    /// Ordinary readers and writers use Storage and the creation marker.
    #[doc(hidden)]
    Fresh,
}

#[derive(Clone, Copy)]
pub struct Slot {
    pub table: Table,
    pub account: Wire,
    pub index: Wire,
}

impl Table {
    pub fn at(self, account: Wire, index: Wire) -> Slot {
        Slot {
            table: self,
            account: account.expect_width(160),
            index: index.expect_width(256),
        }
    }
    pub(crate) fn persistent_domain(self, b: &mut Builder<impl Config>) -> Wire {
        match self {
            Self::Storage => zero(b, DOMAIN_BITS),
            Self::Fresh => b.constant(DOMAIN_BITS, &[FRESH_DOMAIN.into()]),
            Self::Account => b.constant(DOMAIN_BITS, &[ACCOUNT_DOMAIN.into()]),
            Self::Transient => panic!("transient storage is opened and closed by the transaction"),
        }
    }
    fn domain(self, b: &mut Builder<impl Config>, tx: Wire) -> Wire {
        if self == Self::Transient {
            Local::Transient.domain(b, tx)
        } else {
            self.persistent_domain(b)
        }
    }
}

// Select original or reset storage with the same physical bit in the
// execution path and the trie boundary, independent of the domain width.
pub(crate) fn storage_domain(b: &mut Builder<impl Config>, fresh: Wire) -> Wire {
    let flag = b.apply(zero_ext_high, (fresh.expect_width(1), DOMAIN_BITS));
    b.apply(shift_up, (flag, FRESH_BIT))
}

/// The physical namespace has already been resolved. Reads, writes, trie
/// boundaries and rollback all use this same slot history.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct StorageKey {
    pub domain: Bits<DOMAIN_BITS>,
    pub account: Bits<160>,
    pub index: Bits<256>,
}

#[derive(Clone, Copy, Lanes)]
pub(crate) struct SlotState {
    pub time: Bits<64>,
    pub value: Bits<256>,
}

impl StorageKey {
    pub fn new(b: &Builder<impl Config>, domain: Wire, account: Wire, index: Wire) -> Self {
        Self {
            domain: b.typed(domain),
            account: b.typed(account),
            index: b.typed(index),
        }
    }

    fn message(self, state: SlotState) -> [Wire; 5] {
        [
            self.domain.untyped(),
            self.account.untyped(),
            self.index.untyped(),
            state.time.untyped(),
            state.value.untyped(),
        ]
    }

    pub fn open(self, b: &mut Builder<impl Config>, value: Bits<256>) {
        let time = b.literal(0);
        Channel::Slot.send(b, &self.message(SlotState { time, value }));
    }

    pub fn close(self, b: &mut Builder<impl Config>) -> Bits<256> {
        let args = [
            self.domain.untyped(),
            self.account.untyped(),
            self.index.untyped(),
        ];
        let last = SlotState::from_lanes(hints::close_slot::apply(b, args).map(|v| b.to_wtns(v)));
        self.consume(b, last);
        last.value
    }

    pub fn consume(self, b: &mut Builder<impl Config>, state: SlotState) {
        Channel::Slot.receive(b, &self.message(state));
    }

    /// Each access consumes the previous state and publishes a strictly
    /// later one, even when it leaves the value unchanged.
    pub fn advance(
        self,
        b: &mut Builder<impl Config>,
        previous: SlotState,
        time: Bits<64>,
        value: Bits<256>,
    ) {
        previous.time.assert_lt(b, time);
        self.consume(b, previous);
        Channel::Slot.send(b, &self.message(SlotState { time, value }));
    }
}

#[derive(Clone, Copy, Lanes)]
pub(crate) struct Undo {
    pub next: Bits<40>,
    pub key: StorageKey,
    pub old: Bits<256>,
}

#[derive(Clone, Copy, Lanes)]
pub(crate) struct JournalEntry {
    pub time: Bits<64>,
    pub undo: Undo,
}

pub trait Kv {
    fn get(&mut self, key: Slot) -> Wire;
    /// Return the previous value. All tables share the same rollback order.
    fn set(&mut self, key: Slot, value: Wire) -> Wire;
}

impl<C: Config> Kv for Context<'_, '_, C> {
    fn get(&mut self, key: Slot) -> Wire {
        let domain = self.slot_domain(key);
        self.read_key(domain, key.account, key.index)
    }
    fn set(&mut self, key: Slot, value: Wire) -> Wire {
        let writable = zero(self.b, 1);
        assert_equal(self.b, self.hot.read_only(), writable);
        let domain = self.slot_domain(key);
        let old = self.write_key(domain, key.account, key.index, value);
        if key.table == Table::Storage {
            let seen = Local::Written.domain(self.b, self.hot.transaction());
            let cache = Local::Original.domain(self.b, self.hot.transaction());
            let one = self.b.constant(256, &[1, 0, 0, 0]);
            let prior = self.write_key(seen, key.account, key.index, one);
            let seen = self.b.apply(split, (prior, 1)).0;
            let original = self.read_key(cache, key.account, key.index);
            let first = select(self.b, seen, original, old);
            self.write_key(cache, key.account, key.index, first);
        }
        old
    }
}

impl<C: Config> Context<'_, '_, C> {
    fn slot_domain(&mut self, key: Slot) -> Wire {
        assert_ne!(
            key.table,
            Table::Fresh,
            "physical storage domains belong to the walker"
        );
        if key.table == Table::Storage {
            let marker = self.creation_tx(key.account);
            self.storage_namespace(marker)
        } else {
            key.table.domain(self.b, self.hot.transaction())
        }
    }

    fn storage_namespace(&mut self, marker: Wire) -> Wire {
        let original = is_zero(self.b, marker);
        let fresh = self.b.apply(not, original);
        storage_domain(self.b, fresh)
    }

    // Index four is block-local metadata, separate from the four RLP fields.
    pub(crate) fn creation_tx(&mut self, owner: Wire) -> Wire {
        self.account_field(self.b.typed(owner), crate::account::CREATION_TX)
            .untyped()
    }

    pub fn created_in_transaction(&mut self, owner: Wire) -> Wire {
        let tx = self.creation_tx(owner);
        equals(self.b, tx, self.hot.transaction())
    }

    /// The first live write saves the transaction-start word. A creation
    /// in this transaction supersedes any saved value until it reverts.
    pub fn original_storage(&mut self, owner: Wire, index: Wire) -> Wire {
        self.storage_values(owner, index).0
    }

    /// Return (transaction-start, current) for SSTORE pricing in one pass.
    /// Access charging and slot warmth are separate from reading the values.
    pub fn storage_values(&mut self, owner: Wire, index: Wire) -> (Wire, Wire) {
        let changed = Local::Written.domain(self.b, self.hot.transaction());
        let cache = Local::Original.domain(self.b, self.hot.transaction());
        let seen = self.read_key(changed, owner, index);
        let seen = self.b.apply(split, (seen, 1)).0;
        let first = self.read_key(cache, owner, index);
        let marker = self.creation_tx(owner);
        let domain = self.storage_namespace(marker);
        let now = self.read_key(domain, owner, index);
        let original = select(self.b, seen, first, now);
        let created = equals(self.b, marker, self.hot.transaction());
        let none = zero(self.b, 256);
        (select(self.b, created, none, original), now)
    }

    fn touch(&mut self, kind: Local, account: Wire, index: Wire) -> Wire {
        let domain = kind.domain(self.b, self.hot.transaction());
        let one = self.b.constant(256, &[1, 0, 0, 0]);
        let old = self.write_key(domain, account, index, one);
        self.b.apply(split, (old, 1)).0
    }

    /// Seed with authenticated transaction addresses before instruction
    /// dispatch. Later touches use the same journal, even in static frames.
    pub fn touch_account(&mut self, account: Wire) -> Wire {
        let index = zero(self.b, 256);
        self.touch(Local::WarmAccount, account, index)
    }

    /// Return the previous warmth bit and warm (storage owner, slot).
    /// Access-list seeding and static reads use the same reversible history.
    pub fn touch_slot(&mut self, owner: Wire, index: Wire) -> Wire {
        self.touch(Local::WarmSlot, owner, index)
    }

    fn refund_key(&mut self) -> (Wire, Wire, Wire) {
        let domain = Local::Refund.domain(self.b, self.hot.transaction());
        (domain, zero(self.b, 160), zero(self.b, 256))
    }

    /// Transaction-wide, unsigned 64-bit counter before the settlement cap.
    pub fn refund_counter(&mut self) -> Wire {
        let (domain, owner, key) = self.refund_key();
        let word = self.read_key(domain, owner, key);
        checked_narrow(self.b, word, 64)
    }

    /// Apply a signed 32-bit gas adjustment after a successful SSTORE.
    /// A child can consume a parent's credit. The total must stay nonnegative.
    pub fn adjust_refund(&mut self, delta: Wire) {
        let old = self.refund_counter();
        let sign = self.b.apply(split, (delta.expect_width(32), 31)).1;
        let signed = self.b.apply(sign_ext_high, (delta, 64));
        let (next, carry) = overflowing_add(self.b, old, signed);
        // Adding a negative two's-complement value must carry. A positive
        // addition must fit. This rejects both underflow and overflow.
        assert_equal(self.b, carry, sign);
        let word = self.b.apply(zero_ext_high, (next, 256));
        let (domain, owner, key) = self.refund_key();
        self.write_key(domain, owner, key, word);
    }

    pub(crate) fn read_key(&mut self, domain: Wire, account: Wire, index: Wire) -> Wire {
        let clock = self.tick();
        let b = &mut *self.b;
        let time = clock.full(b);
        let key = StorageKey::new(b, domain, account, index);
        let state = SlotState::from_lanes(
            hints::read_slot::apply(b, [domain, account, index, time]).map(|v| b.to_wtns(v)),
        );
        key.advance(b, state, b.typed(time), state.value);
        state.value.untyped()
    }

    pub(crate) fn write_key(
        &mut self,
        domain: Wire,
        account: Wire,
        index: Wire,
        value: Wire,
    ) -> Wire {
        let clock = self.tick();
        let b = &mut *self.b;
        let time = clock.full(b);
        let [prev, old, frontier, head] =
            hints::write_slot::apply(b, [domain, account, index, time, value])
                .map(|v| b.to_wtns(v));
        let key = StorageKey::new(b, domain, account, index);
        let state = SlotState::from_lanes([prev, old]);
        let time = b.typed(time);
        key.advance(b, state, time, b.typed(value));

        // The head is the local timestamp of the last still-live mutation.
        // Its observation time keeps increasing even when a revert moves it back.
        let (tx, step) = clock.parts();
        assert_lt(b, frontier, step);
        Channel::Journal.receive(b, &[tx, frontier, head]);
        Channel::Journal.send(b, &[tx, step, step]);
        let undo = Undo {
            next: b.typed(head),
            key,
            old: state.value,
        };
        Channel::Undo.send(b, &JournalEntry { time, undo }.into_lanes());
        old
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// The frame birth is also its checkpoint. Each worker consumes one
    /// authenticated undo entry and writes the previous value at a new time.
    pub(crate) fn rewind(&mut self) {
        let (tx, step) = self.tick().parts();
        let b = &mut *self.b;
        let mark = self.hot.frame_start();
        let [frontier, head, end, after] =
            hints::rewind::apply(b, [id!(workers::restore_slot), step, mark]).map(|v| b.to_wtns(v));
        assert_lt(b, frontier, step);
        Channel::Journal.receive(b, &[tx, frontier, head]);
        Channel::Rewind.send(b, &[tx, mark, step, head]);
        Channel::Rewind.receive(b, &[tx, mark, end, after]);
        assert_le(b, step, end);
        assert_le(b, after, mark);
        Channel::Journal.send(b, &[tx, end, after]);
        self.hot.clock.step = b.typed(end);
    }

    /// Only transaction settlement releases live undo records. On child
    /// success, an outer revert must still be able to consume them.
    pub(crate) fn close_journal(&mut self) {
        let (tx, step) = self.tick().parts();
        let b = &mut *self.b;
        let [frontier, head, end] = hints::release::apply(
            b,
            [
                id!(workers::release_slot),
                id!(workers::release_fresh),
                id!(workers::release_deletion),
                step,
            ],
        )
        .map(|v| b.to_wtns(v));
        assert_lt(b, frontier, step);
        Channel::Journal.receive(b, &[tx, frontier, head]);
        Channel::Release.send(b, &[tx, head, step]);
        let empty = zero(b, 40);
        Channel::Release.receive(b, &[tx, empty, end]);
        assert_le(b, step, end);
        self.hot.clock.step = b.typed(end);
    }
}
