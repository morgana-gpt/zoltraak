use crate::{Bits, Wire, channels::*, hints};
use rcs::dsl::build::{
    Builder, CallConvention, ComponentIds, Config, Lanes,
    helpers::{broadcast, checked_sub, require, select, zero},
    primitives::*,
};

/// time, code location, gas/height/extent and frame identity.
pub const HOT_WIDTHS: [usize; 4] = [64, 64, 64, 59];

/// A shared handler must authenticate the actual opcode in the hot context.
/// The registry builds a constant membership table. Each opcode bit halves
/// it at build time. Equal branches disappear in the DSL's select helper.
pub(crate) fn accept_opcode(
    b: &mut Builder<impl Config>,
    ids: ComponentIds<'_>,
    args: &[Wire],
) -> Wire {
    let lanes = args
        .try_into()
        .expect("shared EVM handlers require HOT_WIDTHS");
    let opcode = Hot::unpack(b, lanes).opcode;
    let mut allowed = [zero(b, 1); 256];
    let one = b.constant(1, &[1]);
    for id in ids.iter() {
        assert!(
            id < allowed.len(),
            "shared EVM dispatch IDs must fit in one byte"
        );
        allowed[id] = one;
    }
    for bit in 0..8 {
        let flag = b.apply(broadcast, (opcode, bit, 1));
        for i in 0..(allowed.len() >> (bit + 1)) {
            allowed[i] = select(b, flag, allowed[2 * i + 1], allowed[2 * i]);
        }
    }
    require(b, allowed[0]);
    b.apply(zero_ext_high, (opcode, 64))
}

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

/// Packed frame fields carried by a helper borrowing the caller's clock.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct Registers {
    pub location: Bits<64>,
    pub counters: Bits<64>,
    pub identity: Bits<59>,
}

impl From<[Wire; 3]> for Registers {
    fn from(lanes: [Wire; 3]) -> Self {
        Self::from_lanes(lanes)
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
    pub(crate) fn frame_id(&self, b: &mut Builder<impl Config>) -> Wire {
        Clock {
            tx: self.clock.tx,
            step: self.born,
        }
        .full(b)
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

    /// The stable key of the frame and its suspended parent record.
    /// Siblings can reuse a depth. Each has a distinct birth timestamp.
    pub fn frame_id(&mut self) -> Wire {
        self.hot.frame_id(self.b)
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
}

impl<'a, 'cfg, C: CallConvention> Context<'a, 'cfg, C> {
    /// Hand off to an explicitly named continuation without waiting for results.
    pub fn dispatch(mut self, target: Wire) {
        self.tick();
        let lanes @ [time, location, counters, identity] = self.hot.pack(self.b);
        hints::dispatch::apply(self.b, [target, time, location, counters, identity]);
        self.b.constrain_call(target, &lanes, &[]);
    }

    /// Route by the opcode itself, including non-primary IDs of shared handlers.
    pub fn dispatch_opcode(self) {
        let target = self.b.apply(zero_ext_high, (self.hot.opcode, 64));
        self.dispatch(target);
    }

    /// The DSL has already accepted the dispatch ID and authenticated arguments.
    pub fn receive(b: &'a mut Builder<'cfg, C>) -> Self {
        let lanes = std::array::from_fn(|i| b.wtns_input(i));
        let hot = Hot::unpack(b, lanes);
        Self { b, hot }
    }
}
