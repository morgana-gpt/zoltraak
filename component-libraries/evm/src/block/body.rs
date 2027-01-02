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
    extra: Wire,
) {
    env.open(call.clock().b, &[(0, parent.hash.untyped())]);
    history(call, extra, Some(parent.parent.untyped()))
}

pub fn close_history<'cfg, C: CallConvention + 'cfg>(call: &mut impl Clock<'cfg, C>, extra: Wire) {
    history(call, extra, None);
    BlockEnvironment::close(call.clock().b, &[0]);
}

fn history<'cfg, C: CallConvention + 'cfg>(
    call: &mut impl Clock<'cfg, C>,
    extra: Wire,
    expected: Option<Wire>,
) {
    let b = call.clock().b;
    let empty = is_zero(b, extra.expect_width(8));
    if b.branch(empty) {
        return;
    }
    let first = b.constant(32, &[1]);
    let n = b.apply(zero_ext_high, (extra, 32));
    let open = b.constant(1, &[expected.is_some() as u64]);
    let hash = expected.unwrap_or_else(|| zero(b, 256));
    call.call_clocked(id!(ancestor), &[first, n, open, hash], []);
}

const HISTORY: [usize; 6] = [32, 32, 1, 256, 64, 40];
#[component(wtns_inputs=HISTORY)]
pub fn ancestor(b: &mut Builder) {
    let [i, n, open, expected] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let next_hash = if call.b.branch(open) {
        let base = call.b.constant(32, &[2]);
        let image = checked_add(call.b, base, i);
        let input = Buffer::open(&mut call, image);
        let mut raw = input.bytes(call.b);
        let hash = raw.digest(&mut call).untyped();
        assert_equal(call.b, hash, expected);
        let mut fields = raw.list(&mut call);
        raw.finish(call.b);
        // These are already accepted ancestors identified by hash.
        // Only the parent field is needed to authenticate the next link.
        let parent = fields.fixed::<256, _>(&mut call).untyped();
        input.close(&mut call);
        BlockEnvironment::ancestor(call.b, i, Some(hash));
        parent
    } else {
        BlockEnvironment::ancestor(call.b, i, None);
        expected
    };
    let (_, more) = overflowing_sub(call.b, i, n);
    let next = checked_increment(call.b, i);
    let args = [next, n, open, next_hash];
    call.finish_loop(more, &args, (id!(ancestors_done), &args), []);
}

#[component(wtns_inputs=HISTORY)]
pub fn ancestors_done(b: &mut Builder) {
    Clocked::receive(b).reply([]);
}

/// Process one complete withdrawal list. Count is checked against exact
/// list exhaustion. The trie key is the ordinal, independent of the global
/// withdrawal index and validator index carried by the value.
pub fn withdrawals(
    ctx: &mut Context<impl CallConvention>,
    image: Wire,
    count: Wire,
) -> (Wire, Wire) {
    let max = ctx.b.constant(32, &[16]);
    assert_le(ctx.b, count.expect_width(32), max);
    let input = Buffer::open(ctx, image);
    let mut raw = input.bytes(ctx.b);
    let bytes = raw.len(ctx.b).untyped();
    let items = raw.list(ctx);
    raw.finish(ctx.b);
    let empty = is_zero(ctx.b, count);
    if ctx.b.branch(empty) {
        items.finish(ctx.b);
    } else {
        let request = Withdrawals {
            frame: ctx.hot.registers(ctx.b),
            items,
            index: ctx.b.literal(0),
            count: ctx.b.typed(count),
        };
        ctx.call_record::<()>(id!(withdraw), request);
    }
    input.close(ctx);
    (List::Withdrawals.root(ctx.b), bytes)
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
