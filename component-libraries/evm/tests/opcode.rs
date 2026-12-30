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
    for (id, popped) in [(mload::ID, 1), (mstore::ID, 2)] {
        let check = |path: &[bool], count| {
            let c = preview(id, path);
            assert_eq!(c.permutation[0].tuples.len(), count);
            assert_eq!(c.permutation[1].tuples.len(), count);
        };
        let check_unaligned = |path: &[bool]| {
            if id == mload::ID {
                for high in [false, true] {
                    check(&[path, &[high]].concat(), 5);
                }
            } else {
                check(path, 5);
            }
        };
        for (path, count) in [
            (&[true][..], 1),
            (&[false, true], 1),
            (&[false, false, false], 1 + popped), // address out of range
            (&[false, false, true, false, true], 4),
        ] {
            check(path, count);
        }
        check_unaligned(&[false, false, true, false, false]);
        for small in [true, false] {
            // Insufficient expansion gas faults before touching scratch memory.
            check(&[false, false, true, true, small, true], 1 + popped);
            check(&[false, false, true, true, small, false, true], 4);
            check_unaligned(&[false, false, true, true, small, false, false]);
        }
    }
    for (path, target) in [
        (&[true][..], 257),
        (&[false, true, false], 259),
        (&[false, true, true, true, false], 259),
        (&[false, true, true, false, false], 259),
        (&[false, true, true, true, true], 257),
        (&[false, true, true, false, true], 257),
        (&[false, false], 257),
    ] {
        let c = preview(revert::ID, path);
        let call = c.permutation[0].tuples.last().unwrap();
        assert_eq!(c.expression(call[1].expression).constant, [target]);
    }
    for (fee, ok) in [
        (&[false][..], false),
        (&[true, false], true),
        (&[true, true, true, false], true),
        (&[true, true, false, false], true),
        (&[true, true, true, true], false),
        (&[true, true, false, true], false),
    ] {
        let c = preview(mstore8::ID, &[&[false, false][..], fee].concat());
        assert_eq!(c.permutation[0].tuples.len(), 3 + usize::from(ok));
    }
    // Each backing read touches a frame and a scratch cell.
    let windows = [
        (&[false][..], 0),
        (&[true, false, true], 1),
        (&[true, false, false, false], 2),
        (&[true, false, false, true], 2),
        (&[true, true, false, true], 1),
        (&[true, true, false, false, false], 1),
        (&[true, true, false, false, true], 1),
        (&[true, true, true, false], 2),
        (&[true, true, true, true], 2),
    ];
    for (input, a) in windows {
        let failed = [input, &[false]].concat();
        assert_eq!(
            preview(views::ID, &failed).permutation[0].tuples.len(),
            2 + 2 * a
        );
        for (output, b) in windows {
            let path = [input, &[true], output].concat();
            assert_eq!(
                preview(views::ID, &path).permutation[0].tuples.len(),
                2 + 2 * (a + b)
            );
        }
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
            Context::deposit_code,
        );
        b.wtns_return([]);
    }
    #[component(wtns_inputs = evm::HOT_WIDTHS)]
    fn init_revert(b: &mut Builder<Fixture>) {
        let mut ctx = Context::receive(b);
        let n = ctx.b.constant(26, &[1]);
        let output = ctx.paid_range(n, n);
        ctx.finish_frame(
            Outcome::Revert,
            Some(output),
            Fixture::exit,
            Context::deposit_code,
        );
        b.wtns_return([]);
    }
    #[component(wtns_inputs = evm::HOT_WIDTHS)]
    fn init_stop(b: &mut Builder<Fixture>) {
        Context::receive(b).finish_frame(
            Outcome::Success,
            None,
            Fixture::exit,
            Context::deposit_code,
        );
        b.wtns_return([]);
    }
    component_registry!(EXITS: [
        finish = 260, init_revert = 261, init_stop = 262,
        ...common::RUNNER, ...evm::RESOURCES, ...evm::code::IMAGES
    ]);
    for (id, path, target, deposit, rewind) in [
        (finish::ID, &[true][..], 258, false, false),     // root
        (finish::ID, &[false, false], 256, false, false), // CALL
        (finish::ID, &[false, true, true], 256, false, true), // too long
        (finish::ID, &[false, true, false, true], 256, false, true), // cannot pay
        (
            finish::ID,
            &[false, true, false, false, true],
            256,
            false,
            true,
        ), // bad prefix
        (
            finish::ID,
            &[false, true, false, false, false],
            256,
            true,
            false,
        ),
        (init_revert::ID, &[false, true], 256, false, true),
        (
            init_stop::ID,
            &[false, true, false, false, false],
            256,
            true,
            false,
        ),
    ] {
        let c = EXITS.target(id).preview(&Fixture, path).unwrap();
        let dispatch = c.permutation[0].tuples.last().unwrap();
        assert_eq!(c.expression(dispatch[1].expression).constant, [target]);
        let sends = |tag| {
            c.permutation[0]
                .tuples
                .iter()
                .any(|t| c.expression(t[0].expression).constant == [tag])
        };
        assert_eq!(sends(11), deposit); // undo for code hash
        assert_eq!(sends(12), rewind);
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

#[test]
fn compile_all_paths() {
    let program = OPS.target(add::ID).build(&Fixture).unwrap();
    let add = program.paths(program.root);
    assert_eq!(add.len(), 3);
    let paths: Vec<Vec<_>> = add
        .iter()
        .map(|&i| {
            program.components[i]
                .decisions()
                .iter()
                .map(|d| d.taken)
                .collect()
        })
        .collect();
    assert_eq!(paths, [vec![false, false], vec![false, true], vec![true]]);
    let wg1 = program.emit_wg1_crates::<Fixture>();
    let wg2 = program.emit_wg2_crates();
    assert_eq!(wg1.children.len(), OPS.len());
    assert_eq!(wg2.children.len(), OPS.len());
    for unit in wg1.children.values() {
        assert_eq!(unit.source.matches("pub fn visit<").count(), 1);
    }
    let writers: usize = wg2
        .children
        .values()
        .map(|unit| unit.source.matches("pub fn write").count())
        .sum();
    assert_eq!(writers, program.components.len());
    for path in ["00", "01", "1"] {
        assert!(wg2.parent.contains(&format!("__add::write_path_{path}(")));
    }
}
