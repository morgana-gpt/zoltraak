//! Parent history and post-transaction withdrawals. The first two input
//! images are the child and parent headers, followed by older ancestors
//! newest first, signed envelopes, then the canonical withdrawal list.
use super::*;
use crate::{Context, trie::ordered::List};

component_registry!(pub BODY:[ancestor,ancestors_done,withdraw,withdrawn]);

/// Open the environment and the authenticated prefix of BLOCKHASH history.
/// Zero extra ancestors still exposes the immediate parent.
pub fn open_history<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    env: BlockEnvironment,
    parent: &Header,
    extra: Bits<8>,
) {
    env.open(call.clock().b, &[(0, parent.hash)]);
    history(call, extra, Some(parent.parent))
}

pub fn close_history<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    extra: Bits<8>,
) {
    history(call, extra, None);
    BlockEnvironment::close(call.clock().b, &[0]);
}

#[derive(Lanes)]
struct History {
    offset: Bits<32>,
    last: Bits<32>,
    open: Bits<1>,
    expected: Bits<256>,
}

fn history<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    extra: Bits<8>,
    expected: Option<Bits<256>>,
) {
    let b = call.clock().b;
    if extra.is_zero(b).branch(b) {
        return;
    }
    let args = History {
        offset: b.literal(1),
        last: extra.zero_extend(b),
        open: b.literal(expected.is_some() as u64),
        expected: expected.unwrap_or_else(|| b.literal(0)),
    };
    call.call_record::<()>(id!(ancestor), args);
}

#[component(wtns_inputs=clocked::<History>())]
pub fn ancestor(b: &mut Builder) {
    let (mut call, mut history) = Clocked::receive_record::<History>(b);
    let i = history.offset;
    if history.open.branch(call.b) {
        let base = call.b.literal(2);
        let image = base.checked_add(call.b, i);
        let input = Buffer::open(&mut call, image.untyped());
        let mut raw = input.bytes(call.b);
        let hash = raw.digest(&mut call);
        hash.assert_equal(call.b, history.expected);
        let mut fields = raw.list(&mut call);
        raw.finish(call.b);
        // These are already accepted ancestors identified by hash.
        // Only the parent field is needed to authenticate the next link.
        history.expected = fields.fixed::<256, _>(&mut call);
        input.close(&mut call);
        BlockEnvironment::ancestor(call.b, i, Some(hash));
    } else {
        BlockEnvironment::ancestor(call.b, i, None);
    }
    let (_, more) = i.overflowing_sub(call.b, history.last);
    history.offset = i.checked_increment(call.b);
    call.finish_record::<()>(more, history, id!(ancestors_done));
}

#[component(wtns_inputs=clocked::<History>())]
pub fn ancestors_done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

/// Process one complete withdrawal list. Count is checked against exact
/// list exhaustion. The trie key is the ordinal, independent of the global
/// withdrawal index and validator index carried by the value.
pub fn withdrawals(
    ctx: &mut Context<impl CallConvention>,
    image: Bits<32>,
    count: Bits<32>,
) -> (Bits<256>, Bits<32>) {
    let max = ctx.b.literal(16);
    count.assert_le(ctx.b, max);
    let input = Buffer::open(ctx, image.untyped());
    let mut raw = input.bytes(ctx.b);
    let bytes = raw.len(ctx.b);
    let items = raw.list(ctx);
    raw.finish(ctx.b);
    if count.is_zero(ctx.b).branch(ctx.b) {
        items.finish(ctx.b);
    } else {
        let request = Withdrawals {
            frame: ctx.hot.registers(ctx.b),
            items,
            index: ctx.b.literal(0),
            count,
        };
        ctx.call_record::<()>(id!(withdraw), request);
    }
    input.close(ctx);
    let root = List::Withdrawals.root(ctx.b);
    (ctx.b.typed(root), bytes)
}

#[derive(Lanes)]
struct Withdrawals {
    frame: Registers,
    items: rlp::Range,
    index: Bits<32>,
    count: Bits<32>,
}

#[component(wtns_inputs=clocked::<Withdrawals>())]
pub fn withdraw(b: &mut Builder) {
    let (mut call, mut input) = Clocked::receive_record::<Withdrawals>(b);
    let start = input.items.start;
    let mut fields = input.items.list(&mut call);
    let _global = fields.uint::<64, _>(&mut call);
    let _validator = fields.uint::<64, _>(&mut call);
    let address = fields.fixed::<160, _>(&mut call);
    let amount = fields.uint::<64, _>(&mut call);
    fields.finish(call.b);
    let raw = rlp::Range {
        image: input.items.image,
        start,
        end: input.items.start,
    };
    List::Withdrawals.include(&mut call, input.index.untyped(), input.count.untyped(), raw);
    let gwei = call.b.literal::<256>(1_000_000_000);
    let amount = amount.zero_extend::<256>(call.b);
    let (value, high) = call.b.mul256(id!(mul256), gwei.untyped(), amount.untyped());
    let clear = zero(call.b, 256);
    assert_equal(call.b, high, clear);
    call.with_memory(input.frame, |ctx| ctx.credit(address.untyped(), value));
    input.index = input.index.checked_increment(call.b);
    let (_, again) = input.index.overflowing_sub(call.b, input.count);
    call.finish_record::<()>(again, input, id!(withdrawn));
}

#[component(wtns_inputs=clocked::<Withdrawals>())]
pub fn withdrawn(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Withdrawals>(b);
    input.items.finish(call.b);
    input.index.assert_equal(call.b, input.count);
    call.reply([]);
}
