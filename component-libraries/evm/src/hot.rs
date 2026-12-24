use crate::{Wire, channels::*, hints};
use rcs::dsl::build::{Builder, Config, helpers::checked_sub, primitives::*};

/// time, code location, gas/height/extent and frame identity.
pub const HOT_WIDTHS: [usize; 4] = [64, 64, 64, 59];

/// The transaction prefix is fixed. Only the low 40 bits advance, with
/// checked arithmetic even during rollback. Tick zero is the initial state.
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub tx: Wire,
    pub step: Wire,
}

impl Clock {
    pub fn full(self, b: &mut Builder<impl Config>) -> Wire {
        b.apply(join, (self.step, self.tx))
    }
}

/// Decoded handles, kept as affine projections until the next handoff.
pub struct Hot {
    pub(crate) clock: Clock,
    pub(crate) depth: Wire,
    pub(crate) born: Wire,
    pub(crate) gas: Wire,
    pub(crate) height: Wire,
    pub(crate) words: Wire,
    pub(crate) code: Wire,
    pub(crate) pc: Wire,
    pub(crate) opcode: Wire,
    pub(crate) read_only: Wire,
}

impl Hot {
    pub(crate) fn fresh(
        b: &mut Builder<impl Config>,
        clock: Clock,
        depth: Wire,
        code: Wire,
        gas: Wire,
        read_only: Wire,
    ) -> Self {
        Self {
            clock,
            depth,
            read_only: width(read_only, 1),
            born: clock.step,
            gas: width(gas, 32),
            code: width(code, 32),
            height: zero(b, 11),
            words: zero(b, 21),
            pc: zero(b, 32),
            opcode: zero(b, 8),
        }
    }
    pub(crate) fn pack(&self, b: &mut Builder<impl Config>) -> [Wire; 4] {
        [
            self.clock.full(b),
            b.apply(join, (self.pc, self.code)),
            join_words(b, &[self.gas, self.height, self.words]),
            join_words(b, &[self.born, self.depth, self.opcode, self.read_only]),
        ]
    }
    pub(crate) fn unpack(b: &mut Builder<impl Config>, lanes: [Wire; 4]) -> Self {
        for (v, bits) in lanes.into_iter().zip(HOT_WIDTHS) {
            width(v, bits);
        }
        let [time, location, counters, identity] = lanes;
        let (step, tx) = b.apply(split, (time, 40));
        let (pc, code) = b.apply(split, (location, 32));
        let (gas, rest) = b.apply(split, (counters, 32));
        let (height, words) = b.apply(split, (rest, 11));
        let (born, rest) = b.apply(split, (identity, 40));
        let (depth, flags) = b.apply(split, (rest, 10));
        let (opcode, read_only) = b.apply(split, (flags, 8));
        Self {
            clock: Clock { tx, step },
            depth,
            born,
            gas,
            height,
            words,
            code,
            pc,
            opcode,
            read_only,
        }
    }

    pub fn transaction(&self) -> Wire {
        self.clock.tx
    }
    pub fn step(&self) -> Wire {
        self.clock.step
    }
    pub fn depth(&self) -> Wire {
        self.depth
    }
    pub fn frame_start(&self) -> Wire {
        self.born
    }
    pub fn gas(&self) -> Wire {
        self.gas
    }
    pub fn height(&self) -> Wire {
        self.height
    }
    pub fn memory_words(&self) -> Wire {
        self.words
    }
    pub fn code_id(&self) -> Wire {
        self.code
    }
    pub fn pc(&self) -> Wire {
        self.pc
    }
    pub fn read_only(&self) -> Wire {
        self.read_only
    }
    pub fn opcode(&self) -> Wire {
        self.opcode
    }
}

/// A non-copyable execution cursor. Methods that hand control to another
/// component or settle a transaction consume it.
#[must_use]
pub struct Context<'a, 'cfg, C: Config> {
    pub b: &'a mut Builder<'cfg, C>,
    pub(crate) hot: Hot,
}

impl<'a, 'cfg, C: Config> Context<'a, 'cfg, C> {
    pub fn hot(&self) -> &Hot {
        &self.hot
    }

    pub fn set_instruction(&mut self, pc: Wire, opcode: Wire) {
        self.hot.pc = width(pc, 32);
        self.hot.opcode = width(opcode, 8);
    }

    pub fn charge(&mut self, amount: Wire) {
        self.hot.gas = checked_sub(self.b, self.hot.gas, width(amount, 32));
    }

    pub(crate) fn tick(&mut self) -> Clock {
        self.hot.clock.step = bump(self.b, self.hot.clock.step);
        self.hot.clock
    }

    /// Hand off to a component with four unconstrained inputs. The receiving
    /// side authenticates the complete register tuple and its target.
    pub fn dispatch(mut self, target: Wire) {
        self.tick();
        let [time, location, counters, identity] = self.hot.pack(self.b);
        let args = [target, time, location, counters, identity];
        hints::dispatch::apply(self.b, args);
        Channel::Continue.send(self.b, &args);
    }

    /// Use the current component's own registry ID as target.
    pub fn receive(b: &'a mut Builder<'cfg, C>, target: Wire) -> Self {
        let lanes = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
        let [time, location, counters, identity] = lanes;
        Channel::Continue.receive(b, &[width(target, 64), time, location, counters, identity]);
        let hot = Hot::unpack(b, lanes);
        Self { b, hot }
    }
}
