mod common;

use common::Fixture;
use evm::{Context, Evm, Handoff, OpcodeRunner, Outcome, Stack, opcode};
use rcs::dsl::build::{helpers::wrapping_add, primitives::*, *};

fn binary(ctx: &mut Context<impl OpcodeRunner>) -> bool {
    if ctx.stack_underflow(2) {
        return false;
    }
    let fee = ctx.b.constant(32, &[3]);
    ctx.try_charge(fee)
}

#[opcode]
fn add(mut ctx: Context) -> Handoff {
    if !binary(&mut ctx) {
        return ctx.exit(Outcome::Fault);
    }
    let x = ctx.pop();
    let y = ctx.pop();
    let sum = wrapping_add(ctx.b, x, y);
    ctx.push(sum);
    ctx.next()
}

#[opcode]
fn logic(mut ctx: Context) -> Handoff {
    if !binary(&mut ctx) {
        return ctx.exit(Outcome::Fault);
    }
    let x = ctx.pop();
    let y = ctx.pop();
    let opcode = ctx.hot().opcode();
    let (is_or, _) = ctx.b.apply(split, (opcode, 1));
    let both = ctx.b.and(x, y);
    let result = if ctx.b.branch(is_or) {
        let diff = ctx.b.apply(xor, (x, y));
        ctx.b.apply(xor, (both, diff))
    } else {
        both
    };
    ctx.push(result);
    ctx.next()
}

#[opcode]
fn mload(mut ctx: Context) -> Handoff {
    let fee = ctx.b.constant(32, &[3]);
    if ctx.stack_underflow(1) || !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let Some(value) = ctx.try_mload(offset) else {
        return ctx.exit(Outcome::Fault);
    };
    ctx.push(value);
    ctx.next()
}

#[opcode]
fn revert(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(2) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let length = ctx.pop();
    ctx.revert(offset, length)
}

#[opcode]
fn mstore(mut ctx: Context) -> Handoff {
    if !binary(&mut ctx) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let value = ctx.pop();
    if !ctx.try_mstore(offset, value) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

#[opcode]
fn mstore8(mut ctx: Context) -> Handoff {
    if !binary(&mut ctx) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let value = ctx.pop();
    if !ctx.try_mstore8(offset, value) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}

// A shape probe only. An opcode must fault on an invalid returndata slice.
#[component(wtns_inputs = evm::HOT_WIDTHS)]
fn views(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let length = ctx.pop();
    let zero = ctx.b.constant(256, &[0; 4]);
    let a = ctx.calldata().load_padded(offset);
    let d = ctx
        .returndata()
        .try_slice(offset, length)
        .map_or(zero, |mut bytes| bytes.load_padded(zero));
    b.wtns_return([a, d]);
}

component_registry!(OPS: [
    add = 0x01, logic = 0x16..=0x17, mload = 0x51, mstore = 0x52,
    mstore8 = 0x53, revert = 0xfd, views, ...common::RUNNER
]);

#[test]
fn byte_paths() {
    let preview = |id, path: &[bool]| OPS.target(id).preview(&Fixture, path).unwrap();
    // One call plus stack pops, scratch operations and a push on success.
    for (path, count) in [
        (&[true][..], 1),
        (&[false, true], 1),
        (&[false, false, false], 2),
        (&[false, false, true, true], 4),
        (&[false, false, true, false], 5),
    ] {
        let c = preview(mload::ID, path);
        assert_eq!(c.permutation[0].tuples.len(), count);
        assert_eq!(c.permutation[1].tuples.len(), count);
    }
    for (path, target) in [
        (&[true][..], 257),
        (&[false, true], 259),
        (&[false, false], 257),
    ] {
        let c = preview(revert::ID, path);
        let call = c.permutation[0].tuples.last().unwrap();
        assert_eq!(c.expression(call[1].expression).constant, [target]);
    }
    for (path, count) in [
        (&[false, false, false][..], 3),
        (&[false, false, true, true], 4),
        (&[false, false, true, false], 5),
    ] {
        assert_eq!(preview(mstore::ID, path).permutation[0].tuples.len(), count);
    }
    for ok in [false, true] {
        let c = preview(mstore8::ID, &[false, false, ok]);
        assert_eq!(c.permutation[0].tuples.len(), 3 + usize::from(ok));
    }
    // Each backing read touches a frame and a scratch cell.
    for (path, count) in [
        (&[false, false][..], 2),
        (&[false, true, false], 2),
        (&[true, false, true, true, false], 6),
        (&[true, true, true, true, true], 10),
    ] {
        assert_eq!(preview(views::ID, path).permutation[0].tuples.len(), count);
    }
}

#[test]
fn exit_routes_root_call_and_creation() {
    #[component(wtns_inputs = evm::HOT_WIDTHS)]
    fn finish(b: &mut Builder<Fixture>) {
        let mut ctx = Context::receive(b);
        let byte = ctx.b.constant(26, &[1]);
        let output = ctx.paid_range(byte, byte);
        ctx.finish_frame(
            Outcome::Success,
            Some(output),
            Fixture::exit,
            |ctx, code| {
                assert!(code.is_some());
                let fee = ctx.b.constant(32, &[200]);
                ctx.try_charge(fee)
            },
        );
        b.wtns_return([]);
    }
    component_registry!(EXITS: [finish = 260, ...common::RUNNER, ...evm::RESOURCES]);
    for (path, target) in [
        (&[true][..], 258),           // root
        (&[false, false], 256),       // CALL
        (&[false, true, false], 256), // CREATE
        (&[false, true, true], 256),  // deposit failed
    ] {
        let c = EXITS.target(finish::ID).preview(&Fixture, path).unwrap();
        let dispatch = c.permutation[0].tuples.last().unwrap();
        assert_eq!(c.expression(dispatch[1].expression).constant, [target]);
    }
}

#[test]
fn preview_opcode_paths() {
    let check_handoff = |c: &BuiltComponent, id| {
        let call = c.permutation[0].tuples.last().unwrap();
        assert_eq!(
            c.expression(call[0].expression).constant,
            [u64::from(Evm::CALL_TAG)]
        );
        assert_eq!(c.expression(call[1].expression).constant, [id]);
        assert!(
            call[2..]
                .iter()
                .map(|x| x.expression.bits())
                .eq(evm::HOT_WIDTHS)
        );
    };
    for id in [add::ID, logic::ID] {
        let preview = |path: &[bool]| OPS.target(id).preview(&Fixture, path).unwrap();
        for faults in [&[true][..], &[false, true]] {
            let c = preview(faults);
            assert_eq!(c.decisions().len(), faults.len());
            assert_eq!(c.permutation[0].tuples.len(), 1);
            assert_eq!(c.permutation[1].tuples.len(), 1);
            check_handoff(&c, 257);
        }
        let paths: &[&[bool]] = if id == add::ID {
            &[&[false, false]]
        } else {
            &[&[false, false, false], &[false, false, true]]
        };
        for path in paths {
            let c = preview(path);
            assert_eq!(c.permutation[0].tuples.len(), 4);
            assert_eq!(c.permutation[1].tuples.len(), 4);
            check_handoff(&c, 256);
            if id == logic::ID {
                assert!(c.decisions()[2].after_advice > c.decisions()[1].after_advice);
            }
        }
    }
}
