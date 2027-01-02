use crate::{Bits, Wire, hints};
use rcs::dsl::build::{
    Builder, CallConvention, ComponentIds, Config, Lanes,
    helpers::{broadcast, require, select, zero},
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
    let lanes: [Wire; 4] = args
        .try_into()
        .expect("shared EVM handlers require HOT_WIDTHS");
    let opcode = PackedHot::from_lanes(lanes).unpack(b).opcode();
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
pub(crate) struct Timestamp {
    pub tx: Bits<24>,
    pub step: Bits<40>,
}

impl Timestamp {
    pub fn new(b: &Builder<impl Config>, tx: Wire, step: Wire) -> Self {
        Self {
            tx: b.typed(tx),
            step: b.typed(step),
        }
    }

    pub fn parts(self) -> (Wire, Wire) {
        (self.tx.untyped(), self.step.untyped())
    }

    pub fn advance(&mut self, b: &mut Builder<impl Config>) {
        self.step = self.step.checked_increment(b);
    }

    pub fn unpack(b: &mut Builder<impl Config>, time: Bits<64>) -> Self {
        let (step, tx) = time.split(b);
        Self { tx, step }
    }

    pub fn pack(self, b: &mut Builder<impl Config>) -> Bits<64> {
        self.step.join(b, self.tx)
    }

    pub fn full(self, b: &mut Builder<impl Config>) -> Wire {
        self.pack(b).untyped()
    }
}

/// Packed frame fields carried by a helper borrowing the caller's clock.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct Registers {
    pub location: Bits<64>,
    pub counters: Bits<64>,
    pub identity: Bits<59>,
}

impl Registers {
    pub fn wires(self) -> [Wire; 3] {
        self.into_lanes().try_into().expect("three frame lanes")
    }
}

impl From<[Wire; 3]> for Registers {
    fn from(lanes: [Wire; 3]) -> Self {
        Self::from_lanes(lanes)
    }
}

/// Decoded handles, kept as affine projections until the next handoff.
pub struct Hot {
    pub(crate) clock: Timestamp,
    pub(crate) depth: Bits<10>,
    pub(crate) born: Bits<40>,
    pub(crate) gas: Bits<32>,
    pub(crate) height: Bits<11>,
    pub(crate) words: Bits<21>,
    pub(crate) code: Bits<32>,
    pub(crate) pc: Bits<32>,
    pub(crate) opcode: Bits<8>,
    pub(crate) read_only: Bits<1>,
}

impl Hot {
    pub(crate) fn fresh(
        b: &mut Builder<impl Config>,
        clock: Timestamp,
        depth: Wire,
        code: Wire,
        gas: Wire,
        read_only: Bits<1>,
    ) -> Self {
        Self {
            clock,
            depth: b.typed(depth),
            read_only,
            born: clock.step,
            gas: b.typed(gas),
            code: b.typed(code),
            height: b.literal(0),
            words: b.literal(0),
            pc: b.literal(0),
            opcode: b.literal(0),
        }
    }

    pub(crate) fn registers(&self, b: &mut Builder<impl Config>) -> Registers {
        let location = self.pc.join(b, self.code);
        let gas_height: Bits<43> = self.gas.join(b, self.height);
        let counters = gas_height.join(b, self.words);
        let frame: Bits<50> = self.born.join(b, self.depth);
        let instruction: Bits<58> = frame.join(b, self.opcode);
        let identity = instruction.join(b, self.read_only);
        Registers {
            location,
            counters,
            identity,
        }
    }

    pub(crate) fn pack(&self, b: &mut Builder<impl Config>) -> PackedHot {
        let time = self.clock.full(b);
        PackedHot {
            time: b.typed(time),
            frame: self.registers(b),
        }
    }

    pub(crate) fn from_registers(
        b: &mut Builder<impl Config>,
        clock: Timestamp,
        regs: Registers,
    ) -> Self {
        let (pc, code) = regs.location.split::<32, 32>(b);
        let (gas, rest) = regs.counters.split::<32, 32>(b);
        let (height, words) = rest.split::<11, 21>(b);
        let (born, rest) = regs.identity.split::<40, 19>(b);
        let (depth, flags) = rest.split::<10, 9>(b);
        let (opcode, read_only) = flags.split::<8, 1>(b);
        Self {
            clock,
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

    // Raw projections for mixed-width channel, advice and opcode interfaces.
    pub fn transaction(&self) -> Wire {
        self.clock.tx.untyped()
    }
    pub fn step(&self) -> Wire {
        self.clock.step.untyped()
    }
    pub fn depth(&self) -> Wire {
        self.depth.untyped()
    }
    pub(crate) fn frame_id(&self, b: &mut Builder<impl Config>) -> Wire {
        Timestamp {
            tx: self.clock.tx,
            step: self.born,
        }
        .full(b)
    }
    pub fn frame_start(&self) -> Wire {
        self.born.untyped()
    }
    pub fn gas(&self) -> Wire {
        self.gas.untyped()
    }
    pub fn height(&self) -> Wire {
        self.height.untyped()
    }
    pub fn memory_words(&self) -> Wire {
        self.words.untyped()
    }
    pub fn code_id(&self) -> Wire {
        self.code.untyped()
    }
    pub fn pc(&self) -> Wire {
        self.pc.untyped()
    }
    pub fn read_only(&self) -> Wire {
        self.read_only.untyped()
    }
    pub fn opcode(&self) -> Wire {
        self.opcode.untyped()
    }
}

/// A handoff carries the full clock. A clocked helper only needs Registers.
#[derive(Clone, Copy, Lanes)]
pub(crate) struct PackedHot {
    time: Bits<64>,
    frame: Registers,
}

impl PackedHot {
    pub(crate) fn wires(self) -> [Wire; 4] {
        self.into_lanes().try_into().expect("four hot lanes")
    }

    pub(crate) fn unpack(self, b: &mut Builder<impl Config>) -> Hot {
        let clock = Timestamp::unpack(b, self.time);
        Hot::from_registers(b, clock, self.frame)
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
        self.hot.pc = self.b.typed(pc);
        self.hot.opcode = self.b.typed(opcode);
    }

    pub(crate) fn advance_pc(&mut self) {
        self.hot.pc = self.hot.pc.checked_increment(self.b);
    }

    pub fn charge(&mut self, amount: Wire) {
        self.hot.gas = self.hot.gas.checked_sub(self.b, self.b.typed(amount));
    }

    pub(crate) fn tick(&mut self) -> Timestamp {
        self.hot.clock.advance(self.b);
        self.hot.clock
    }
}

impl<'a, 'cfg, C: CallConvention> Context<'a, 'cfg, C> {
    /// Hand off to an explicitly named continuation without waiting for results.
    pub fn dispatch(mut self, target: Wire) {
        self.tick();
        let lanes @ [time, location, counters, identity] = self.hot.pack(self.b).wires();
        hints::dispatch::apply(self.b, [target, time, location, counters, identity]);
        self.b.constrain_call(target, &lanes, &[]);
    }

    /// Route by the opcode itself, including non-primary IDs of shared handlers.
    pub fn dispatch_opcode(self) {
        let target = self.hot.opcode.zero_extend::<64>(self.b).untyped();
        self.dispatch(target);
    }

    /// The DSL has already accepted the dispatch ID and authenticated arguments.
    pub fn receive(b: &'a mut Builder<'cfg, C>) -> Self {
        let packed = b.input_lanes(0);
        Self::resume(b, packed)
    }

    pub(crate) fn resume(b: &'a mut Builder<'cfg, C>, packed: PackedHot) -> Self {
        let hot = packed.unpack(b);
        Self { b, hot }
    }
}
