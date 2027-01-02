//! A transaction's log list is ordinary journaled data. Owner zero holds
//! the length. One-based owners hold a header, up to four topics, then
//! successive words of the captured data. Rewind also restores the length.
use crate::{
    Bits, Clock, Clocked, Context, MemoryRange, Wire, bytes::copy::copy_done,
    bytes::stream::PaidBytes, clocked, hot::Registers, storage::Local,
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Lanes, component,
    helpers::{
        assert_equal, assert_lt, checked_add, checked_increment, checked_narrow, join_words, zero,
    },
    id,
    primitives::*,
};

const DATA: u64 = 5;

/// Traverse the surviving logs in journal order. The caller skips an
/// empty list. Each pass carries its own accumulator alongside the cursor.
#[derive(Lanes)]
pub(crate) struct LogPass<T> {
    pub frame: Registers,
    pub index: Bits<32>,
    pub count: Bits<32>,
    pub state: T,
}

impl<T: Lanes> LogPass<T> {
    pub fn advance(mut self, call: Clocked<impl CallConvention>, done: Wire) {
        self.index = self.index.checked_increment(call.b);
        let (_, more) = self.index.overflowing_sub(call.b, self.count);
        call.finish_record::<T>(more, self, done);
    }
}

fn field(b: &mut Builder<impl Config>, index: u64) -> Wire {
    b.constant(32, &[index])
}

impl<'a, 'cfg, C: Config> Context<'a, 'cfg, C> {
    fn log_key(&mut self, entry: Wire, field: Wire) -> (Wire, Wire, Wire) {
        let domain = Local::Log.domain(self.b, self.hot.transaction());
        let owner = self.b.apply(zero_ext_high, (entry.expect_width(32), 160));
        let index = self.b.apply(zero_ext_high, (field.expect_width(32), 256));
        (domain, owner, index)
    }

    fn write_log(&mut self, entry: Wire, field: Wire, value: Wire) {
        let (domain, owner, index) = self.log_key(entry, field);
        self.write_key(domain, owner, index, value);
    }

    fn read_log(&mut self, entry: Wire, field: Wire) -> Wire {
        let (domain, owner, index) = self.log_key(entry, field);
        self.read_key(domain, owner, index)
    }

    /// Number of currently live logs. Bind the final list at successful
    /// root exit, before settlement closes transaction-local histories.
    pub fn log_count(&mut self) -> Wire {
        let zero = zero(self.b, 32);
        let value = self.read_log(zero, zero);
        checked_narrow(self.b, value, 32)
    }

    /// Receipt access uses zero-based ordinals and proves membership.
    pub fn log_at(&mut self, ordinal: Wire) -> Log<'_, 'a, 'cfg, C> {
        let count = self.log_count();
        assert_lt(self.b, ordinal.expect_width(32), count);
        let entry = checked_increment(self.b, ordinal);
        let header = field(self.b, 0);
        let packed = self.read_log(entry, header);
        let (emitter, high) = self.b.apply(split, (packed, 160));
        let (topics, high) = self.b.apply(split, (high, 3));
        let length = self.b.apply(split, (high, 26)).0;
        Log {
            ctx: self,
            entry,
            emitter,
            topics,
            length,
        }
    }
}

impl<C: CallConvention> Context<'_, '_, C> {
    /// Append the exact range from the emitting frame. The opcode pays
    /// for expansion, bytes and topics. Capture data before RAM is reused.
    pub fn emit_log(&mut self, range: MemoryRange, topics: &[Wire]) {
        assert!(topics.len() <= 4);
        let writable = zero(self.b, 1);
        assert_equal(self.b, writable, self.hot.read_only());
        let account = self.frame_account();
        let input = PaidBytes::new(self, range);
        let count = self.log_count();
        let entry = checked_increment(self.b, count);
        let value = self.b.apply(zero_ext_high, (entry, 256));
        let counter = field(self.b, 0);
        self.write_log(counter, counter, value);
        let n = self.b.constant(3, &[topics.len() as u64]);
        let packed = join_words(self.b, &[account, n, input.left.untyped()]);
        let header = self.b.apply(zero_ext_high, (packed, 256));
        self.write_log(entry, counter, header);
        for (i, &topic) in topics.iter().enumerate() {
            let slot = field(self.b, 1 + i as u64);
            self.write_log(entry, slot, topic.expect_width(256));
        }
        // A zero-length log is still an entry. Check its data length in
        // the worker so several emissions do not duplicate all subsequent
        // operations for every combination of empty and nonempty fields.
        let args = LogData {
            input,
            entry: self.b.typed(entry),
            slot: self.b.literal(DATA),
        };
        self.call_record::<()>(id!(data_step), args);
    }
}

#[derive(Lanes)]
struct LogData {
    input: PaidBytes,
    entry: Bits<32>,
    slot: Bits<32>,
}

#[component(wtns_inputs = clocked::<LogData>())]
pub fn data_step(b: &mut Builder) {
    let (mut call, mut data) = Clocked::receive_record::<LogData>(b);
    let empty = data.input.left.is_zero(call.b);
    if empty.branch(call.b) {
        return call.reply([]);
    }
    let chunk = data.input.take(&mut call);
    call.with_memory(data.input.frame, |ctx| {
        ctx.write_log(data.entry.untyped(), data.slot.untyped(), chunk.word())
    });
    data.slot = data.slot.checked_increment(call.b);
    let more = data.input.left.is_zero(call.b).not(call.b);
    call.finish_loop(
        more.untyped(),
        &data.into_lanes(),
        (id!(copy_done), &[]),
        [],
    );
}

/// A receipt reader borrows the current cursor. All topic and data indices
/// are 32 bits. Unused high bytes of the last data word are constrained zero.
pub struct Log<'r, 'a, 'cfg, C: Config> {
    ctx: &'r mut Context<'a, 'cfg, C>,
    entry: Wire,
    emitter: Wire,
    topics: Wire,
    length: Wire,
}

impl<C: Config> Log<'_, '_, '_, C> {
    pub fn emitter(&self) -> Wire {
        self.emitter
    }
    pub fn topic_count(&self) -> Wire {
        self.topics
    }
    pub fn byte_len(&self) -> Wire {
        self.length
    }

    pub fn topic(&mut self, i: Wire) -> Wire {
        let n = self.ctx.b.apply(zero_ext_high, (self.topics, 32));
        assert_lt(self.ctx.b, i.expect_width(32), n);
        let slot = checked_increment(self.ctx.b, i);
        self.ctx.read_log(self.entry, slot)
    }

    pub fn data_word(&mut self, i: Wire) -> Wire {
        // Widen before multiplying to prevent high indices from wrapping.
        let i = i.expect_width(32);
        let wide = self.ctx.b.apply(zero_ext_high, (i, 37));
        let offset = self.ctx.b.apply(shift_up, (wide, 5));
        let len = self.ctx.b.apply(zero_ext_high, (self.length, 37));
        assert_lt(self.ctx.b, offset, len);
        let first = field(self.ctx.b, DATA);
        let slot = checked_add(self.ctx.b, i, first);
        self.ctx.read_log(self.entry, slot)
    }
}
