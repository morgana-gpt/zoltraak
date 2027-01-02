//! One ordered catalogue per block. Its input values must be authenticated
//! by the surrounding program. Each persistent key has a matching closure.
//! Scratch and transient boundaries are generated from the touched set.
use crate::{Context, Slot, Wire, channels::*, hints, workers};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{assert_equal, checked_add, checked_sub, select, zero},
    id,
    primitives::{not, split, zero_ext_high},
    scoped,
};

#[derive(Default)]
pub struct Catalog {
    last_code: Option<(Wire, Wire)>,
    last_slot: Option<Wire>,
}

#[scoped]
fn consecutive_code(b: &mut Builder, prev_image: Wire, prev_index: Wire, image: Wire, index: Wire) {
    // The image stays the same or increases by exactly one, without wrap.
    let delta = checked_sub(b, image, prev_image);
    let (new_image, high) = b.apply(split, (delta, 1));
    let clear = zero(b, 31);
    assert_equal(b, high, clear);

    // Reset on a new image, otherwise advance the word index without wrap.
    let first = zero(b, 32);
    let base = select(b, new_image, first, prev_index);
    let same = b.apply(not, new_image);
    let step = b.apply(zero_ext_high, (same, 32));
    let expected = checked_add(b, base, step);
    assert_equal(b, index, expected);
}

impl Catalog {
    /// Publish consecutive images from 1, each with consecutive words from 0.
    /// The caller binds the word to deployment or an authenticated code hash.
    pub fn publish(&mut self, b: &mut Builder<impl Config>, image: Wire, index: Wire, word: Wire) {
        let (image, index) = (width(image, 32), width(index, 32));
        if let Some((prev_image, prev_index)) = self.last_code.replace((image, index)) {
            consecutive_code(b, prev_image, prev_index, image, index);
        } else {
            let one = b.constant(32, &[1]);
            let first = zero(b, 32);
            assert_equal(b, image, one);
            assert_equal(b, index, first);
        }
        publish_word(b, image, index, word);
    }

    /// Open original storage, account fields and then fresh storage, sorted
    /// by account and index in each table. One opening spans the block.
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

/// The caller authenticates the sequence of image and word indices.
pub(crate) fn publish_word(b: &mut Builder<impl Config>, image: Wire, index: Wire, word: Wire) {
    hints::publish::apply(b, [image, index, word]);
    let start = zero(b, 64);
    Channel::Code.send(b, &[image, index, start, word]);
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
        close_history(self, domain, key.account, key.index)
    }
}

pub(crate) fn close_history(
    b: &mut Builder<impl Config>,
    domain: Wire,
    owner: Wire,
    index: Wire,
) -> Wire {
    let [time, value] = hints::close_slot::apply(b, [domain, owner, index]).map(|v| b.to_wtns(v));
    Channel::Slot.receive(b, &[domain, owner, index, time, value]);
    value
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
