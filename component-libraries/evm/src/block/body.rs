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
    env.open(call.clock().b, &[(0, parent.hash)]);
    history(call, extra, Some(parent.parent))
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
        let hash = raw.digest(&mut call);
        assert_equal(call.b, hash, expected);
        let mut fields = raw.list(&mut call);
        raw.finish(call.b);
        // These are already accepted ancestors identified by hash.
        // Only the parent field is needed to authenticate the next link.
        let parent = fields.fixed(&mut call, 32);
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
    let bytes = raw.len(ctx.b);
    let items = raw.list(ctx);
    raw.finish(ctx.b);
    let empty = is_zero(ctx.b, count);
    if ctx.b.branch(empty) {
        items.finish(ctx.b);
    } else {
        let [a, c, d] = ctx.hot.registers(ctx.b).wires();
        let i = zero(ctx.b, 32);
        ctx.call_clocked(
            id!(withdraw),
            &[a, c, d, image, items.start, items.end, i, count],
            [],
        );
    }
    input.close(ctx);
    (List::Withdrawals.root(ctx.b), bytes)
}

const ITEMS: [usize; 10] = [64, 64, 59, 32, 32, 32, 32, 32, 64, 40];
#[component(wtns_inputs=ITEMS)]
pub fn withdraw(b: &mut Builder) {
    let [a, c, d, image, start, end, index, count] = std::array::from_fn(|i| b.wtns_input(i));
    let mut call = Clocked::receive(b);
    let mut items = rlp::Range { image, start, end };
    let mut fields = items.list(&mut call);
    let _global = fields.uint(&mut call, 64);
    let _validator = fields.uint(&mut call, 64);
    let address = fields.fixed(&mut call, 20);
    let amount = fields.uint(&mut call, 64);
    fields.finish(call.b);
    let raw = rlp::Range {
        image,
        start,
        end: items.start,
    };
    List::Withdrawals.include(&mut call, index, count, raw);
    let gwei = call.b.constant(256, &[1_000_000_000, 0, 0, 0]);
    let amount = call.b.apply(zero_ext_high, (amount, 256));
    let (value, high) = call.b.mul256(id!(mul256), gwei, amount);
    let clear = zero(call.b, 256);
    assert_equal(call.b, high, clear);
    call.with_memory([a, c, d], |ctx| ctx.credit(address, value));
    let next = checked_increment(call.b, index);
    let (_, again) = overflowing_sub(call.b, next, count);
    let args = [a, c, d, image, items.start, end, next, count];
    call.finish_loop(again, &args, (id!(withdrawn), &args), []);
}

#[component(wtns_inputs=ITEMS)]
pub fn withdrawn(b: &mut Builder) {
    assert_equal(b, b.wtns_input(4), b.wtns_input(5));
    assert_equal(b, b.wtns_input(6), b.wtns_input(7));
    Clocked::receive(b).reply([]);
}
