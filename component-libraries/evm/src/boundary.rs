//! One ordered catalogue per block. Its input values must be authenticated
//! by the surrounding program. Each persistent key has a matching closure.
//! Scratch and transient boundaries are generated from the touched set.
use crate::{Context, Slot, Wire, channels::*, hints, workers};
use rcs::dsl::build::{Builder, Config, id};

#[derive(Default)]
pub struct Catalog {
    last_code: Option<Wire>,
    last_slot: Option<Wire>,
}

impl Catalog {
    /// Publish words in increasing (image, index) order, once per image.
    /// The caller binds the word to deployment or an authenticated code hash.
    pub fn publish(&mut self, b: &mut Builder<impl Config>, image: Wire, index: Wire, word: Wire) {
        let key = join_words(b, &[width(index, 32), width(image, 32)]);
        if let Some(prev) = self.last_code.replace(key) {
            before(b, prev, key);
        } else {
            let empty = zero(b, 32);
            before(b, empty, image);
        }
        hints::publish::apply(b, [image, index, word]);
        let start = zero(b, 64);
        Channel::Code.send(b, &[image, index, start, word]);
    }

    /// Open storage first and then account fields, sorted by account and
    /// index within each table. One opening covers all transactions.
    pub fn open(&mut self, b: &mut Builder<impl Config>, key: Slot, initial: Wire) {
        let domain = key.table.persistent_domain(b);
        let packed = join_words(b, &[key.index, key.account, domain]);
        if let Some(prev) = self.last_slot.replace(packed) {
            before(b, prev, packed);
        }
        hints::open_slot::apply(b, [domain, key.account, key.index, initial]);
        let start = zero(b, 64);
        Channel::Slot.send(b, &[domain, key.account, key.index, start, initial]);
    }
}

/// Closing can be done by a different component after all transactions.
/// Match each returned value to the application's authenticated output.
pub trait Boundary {
    fn close_code(&mut self, image: Wire, index: Wire);
    fn close_slot(&mut self, key: Slot) -> Wire;
}

impl<C: Config> Boundary for Builder<'_, C> {
    fn close_code(&mut self, image: Wire, index: Wire) {
        let [time, value] = hints::close_code::apply(self, [image, index]).map(|v| self.to_wtns(v));
        Channel::Code.receive(self, &[image, index, time, value]);
    }
    fn close_slot(&mut self, key: Slot) -> Wire {
        let domain = key.table.persistent_domain(self);
        let [time, value] = hints::close_slot::apply(self, [domain, key.account, key.index])
            .map(|v| self.to_wtns(v));
        Channel::Slot.receive(self, &[domain, key.account, key.index, time, value]);
        value
    }
}

impl<C: Config> Context<'_, '_, C> {
    pub(crate) fn close_local_histories(&mut self) {
        let b = &mut *self.b;
        let end = self.hot.clock.full(b);
        let [scratch, transient] = hints::close_local::apply(
            b,
            [
                end,
                id!(workers::close_scratch),
                id!(workers::close_transient),
            ],
        )
        .map(|v| b.to_wtns(v));
        for (channel, cursor) in [
            (Channel::ScratchBoundary, scratch),
            (Channel::TransientBoundary, transient),
        ] {
            let empty = zero(b, cursor.bits());
            channel.send(b, &[end, empty]);
            channel.receive(b, &[end, cursor]);
        }
    }
}
