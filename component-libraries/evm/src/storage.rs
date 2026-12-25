//! One sparse map and one undo order across all address spaces.
use crate::{Context, Wire, channels::*, hints, workers};
use rcs::dsl::build::{Builder, Config, id, primitives::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Storage,
    Account,
    Transient,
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
            account: width(account, 160),
            index: width(index, 256),
        }
    }
    pub(crate) fn persistent_domain(self, b: &mut Builder<impl Config>) -> Wire {
        match self {
            Self::Storage => zero(b, 26),
            Self::Account => b.constant(26, &[1 << 24]),
            Self::Transient => panic!("transient storage is opened and closed by the transaction"),
        }
    }
    fn domain(self, b: &mut Builder<impl Config>, tx: Wire) -> Wire {
        if self == Self::Transient {
            b.apply(zero_ext_high, (tx, 26))
        } else {
            self.persistent_domain(b)
        }
    }
}

pub trait Kv {
    fn get(&mut self, key: Slot) -> Wire;
    /// Return the previous value. All tables share the same rollback order.
    fn set(&mut self, key: Slot, value: Wire) -> Wire;
}

impl<C: Config> Kv for Context<'_, '_, C> {
    fn get(&mut self, key: Slot) -> Wire {
        let domain = key.table.domain(self.b, self.hot.clock.tx);
        self.read_key(domain, key.account, key.index)
    }
    fn set(&mut self, key: Slot, value: Wire) -> Wire {
        let writable = zero(self.b, 1);
        equal(self.b, self.hot.read_only, writable);
        let domain = key.table.domain(self.b, self.hot.clock.tx);
        self.write_key(domain, key.account, key.index, value)
    }
}

impl<C: Config> Context<'_, '_, C> {
    fn local_domain(&mut self, tag: u64) -> Wire {
        let tag = self.b.constant(2, &[tag]);
        self.b.apply(join, (self.hot.clock.tx, tag))
    }

    /// Seed with authenticated transaction addresses before instruction
    /// dispatch. Later touches use the same journal, even in static frames.
    pub fn touch_account(&mut self, account: Wire) -> Wire {
        let domain = self.local_domain(1);
        let key = zero(self.b, 256);
        let one = self.b.constant(256, &[1, 0, 0, 0]);
        let old = self.write_key(domain, account, key, one);
        self.b.apply(split, (old, 1)).0
    }

    fn read_key(&mut self, domain: Wire, account: Wire, index: Wire) -> Wire {
        let clock = self.tick();
        let b = &mut *self.b;
        let time = clock.full(b);
        let [prev, word] =
            hints::read_slot::apply(b, [domain, account, index, time]).map(|v| b.to_wtns(v));
        before(b, prev, time);
        Channel::Slot.receive(b, &[domain, account, index, prev, word]);
        Channel::Slot.send(b, &[domain, account, index, time, word]);
        word
    }

    fn write_key(&mut self, domain: Wire, account: Wire, index: Wire, value: Wire) -> Wire {
        let clock = self.tick();
        let b = &mut *self.b;
        let time = clock.full(b);
        let [prev, old, frontier, head] =
            hints::write_slot::apply(b, [domain, account, index, time, value])
                .map(|v| b.to_wtns(v));
        before(b, prev, time);
        Channel::Slot.receive(b, &[domain, account, index, prev, old]);
        Channel::Slot.send(b, &[domain, account, index, time, value]);

        // The head is the local timestamp of the last still-live mutation.
        // Its observation time keeps increasing even when a revert moves it back.
        before(b, frontier, clock.step);
        Channel::Journal.receive(b, &[clock.tx, frontier, head]);
        Channel::Journal.send(b, &[clock.tx, clock.step, clock.step]);
        Channel::Undo.send(b, &[time, head, domain, account, index, old]);
        old
    }
}

impl<C: Config> Context<'_, '_, C> {
    /// The frame birth is also its checkpoint. Each worker consumes one
    /// authenticated undo entry and writes the previous value at a new time.
    pub(crate) fn rewind(&mut self) {
        let start = self.tick();
        let b = &mut *self.b;
        let mark = self.hot.born;
        let [frontier, head, end, after] =
            hints::rewind::apply(b, [id!(workers::restore_slot), start.step, mark])
                .map(|v| b.to_wtns(v));
        before(b, frontier, start.step);
        Channel::Journal.receive(b, &[start.tx, frontier, head]);
        Channel::Rewind.send(b, &[start.tx, mark, start.step, head]);
        Channel::Rewind.receive(b, &[start.tx, mark, end, after]);
        at_most(b, start.step, end);
        at_most(b, after, mark);
        Channel::Journal.send(b, &[start.tx, end, after]);
        self.hot.clock.step = end;
    }

    /// Only transaction settlement releases live undo records. On child
    /// success, an outer revert must still be able to consume them.
    pub(crate) fn close_journal(&mut self) {
        let now = self.tick();
        let b = &mut *self.b;
        let [frontier, head] =
            hints::release::apply(b, [id!(workers::release_slot), now.step]).map(|v| b.to_wtns(v));
        before(b, frontier, now.step);
        Channel::Journal.receive(b, &[now.tx, frontier, head]);
        Channel::Release.send(b, &[now.tx, head]);
        let empty = zero(b, 40);
        Channel::Release.receive(b, &[now.tx, empty]);
    }
}
