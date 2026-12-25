//! Build the real registry, including its acceptance constraints. This
//! fixture only observes the final transfer. It never executes a DAG path.
use evm::{
    Context, Evm, HOT_WIDTHS, MemoryRange, OpcodeRunner, Outcome,
    opcodes::{self, OPCODES, arithmetic},
};
use rcs::dsl::build::{custom::mul256, *};

component_registry!(PREVIEW: [...OPCODES, mul256 = 260, arithmetic::power = 261]);
use std::cell::RefCell;

const NEXT: u64 = 256;
const FAULT: u64 = 257;
const STOP: u64 = 258;
const REVERT: u64 = 259;

#[derive(Default)]
struct Inspect(RefCell<Vec<usize>>);

impl Config for Inspect {
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = 64;
    const WORD_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

impl CallConvention for Inspect {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[AffineUN]) -> AffineUN {
        *b.config().0.borrow_mut() = ids.iter().collect();
        Evm::accept(b, ids, args)
    }
    fn call_tuple(
        b: &mut Builder<Self>,
        target: AffineUN,
        args: &[AffineUN],
        results: &[AffineUN],
    ) -> Vec<AffineUN> {
        Evm::call_tuple(b, target, args, results)
    }
}

impl OpcodeRunner for Inspect {
    fn next_at(mut ctx: Context<Self>, pc: AffineUN) {
        ctx.set_instruction(pc, ctx.hot().opcode());
        let target = ctx.b.constant(64, &[NEXT]);
        ctx.dispatch(target)
    }
    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        if let Some(range) = output {
            assert_ne!(outcome, Outcome::Fault);
            assert_eq!((range.offset().bits(), range.byte_len().bits()), (256, 256));
        }
        let id = match outcome {
            Outcome::Success => STOP,
            Outcome::Revert => REVERT,
            Outcome::Fault => FAULT,
        };
        let target = ctx.b.constant(64, &[id]);
        ctx.dispatch(target)
    }
}

fn path(id: &'static str, choices: &[bool], target: u64, counts: (usize, usize)) -> BuiltComponent {
    let fixture = Inspect::default();
    let c = PREVIEW.target(id).preview(&fixture, choices).unwrap();
    assert!(
        c.decisions()
            .iter()
            .map(|d| d.taken)
            .eq(choices.iter().copied())
    );
    let [left, right] = &c.permutation;
    assert_eq!(
        (left.tuples.len(), right.tuples.len()),
        counts,
        "{id} {choices:?}"
    );
    for side in [left, right] {
        let call = side.tuples.last().unwrap();
        assert!(
            call.iter()
                .map(|x| x.expression.bits())
                .eq([8, 64].into_iter().chain(HOT_WIDTHS))
        );
        assert_eq!(
            c.expression(call[0].expression).constant,
            [u64::from(Evm::CALL_TAG)]
        );
    }
    let send = left.tuples.last().unwrap();
    assert_eq!(
        c.expression(send[1].expression).constant,
        [target],
        "{id} {choices:?}"
    );
    c
}

fn faults(id: &'static str) {
    path(id, &[true], FAULT, (1, 1));
    path(id, &[false, true], FAULT, (1, 1));
}

// Reconstruct the choice sequence independently by scanning bits from high to low.
fn choices(bytes: &[u8], op: u8) -> Vec<bool> {
    let mut candidates = bytes.to_vec();
    let mut path = vec![false, false];
    for bit in (0..8).rev() {
        let mask = 1 << bit;
        if candidates.iter().any(|x| (x ^ op) & mask != 0) {
            path.push(op & mask != 0);
            candidates.retain(|x| (x ^ op) & mask == 0);
        }
    }
    assert_eq!(candidates, [op]);
    path
}

#[test]
fn registry_covers_only_assigned_osaka_bytes_and_one_shared_invalid_handler() {
    let mut assigned = [None; 256];
    for id in OPCODES.symbols::<{ OPCODES.len() }>() {
        let fixture = Inspect::default();
        let path: &[bool] = if matches!(id, opcodes::stop::ID | opcodes::invalid::ID) {
            &[]
        } else {
            &[true]
        };
        PREVIEW.target(id).preview(&fixture, path).unwrap();
        for byte in fixture.0.into_inner() {
            assert!(assigned[byte].replace(id).is_none());
        }
    }
    for (byte, handler) in assigned.into_iter().enumerate() {
        let defined = matches!(byte,0x00..=0x0b|0x10..=0x1e|0x20|0x30..=0x4a|0x50..=0x9f|0xa0..=0xa4|0xf0..=0xf5|0xfa|0xfd|0xff);
        let ready = matches!(byte,0x00..=0x0b|0x10..=0x1e|0x30|0x33..=0x36|0x3d|0x50..=0x53|0x58..=0x5d|0x5f|0x80..=0x9f|0xf3|0xfd);
        assert_eq!(handler == Some(opcodes::invalid::ID), !defined, "{byte:#x}");
        assert_eq!(handler.is_some(), !defined || ready, "{byte:#x}");
        if (0x80..=0x8f).contains(&byte) {
            assert_eq!(handler, Some(opcodes::dup::ID));
        }
        if (0x90..=0x9f).contains(&byte) {
            assert_eq!(handler, Some(opcodes::swap::ID));
        }
    }
}

#[test]
fn arithmetic_and_read_paths() {
    for (id, bytes) in [
        (
            arithmetic::binary::ID,
            &[
                0x01, 0x03, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x1a, 0x1b, 0x1c, 0x1d,
            ][..],
        ),
        (arithmetic::unary::ID, &[0x15, 0x19]),
        (
            opcodes::read::ID,
            &[0x30, 0x33, 0x34, 0x36, 0x3d, 0x58, 0x59, 0x5a, 0x5f],
        ),
    ] {
        faults(id);
        for &byte in bytes {
            let count = match byte {
                0x15 | 0x19 | 0x30..=0x3d => 3,
                0x58..=0x5f => 2,
                _ => 4,
            };
            let c = path(id, &choices(bytes, byte), NEXT, (count, count));
            // A lookahead decision by itself would leave all aliases valid.
            // Check the full-byte equality emitted at the selected leaf.
            assert!(
                c.boolean
                    .rows
                    .iter()
                    .any(|[a, b, z]| a.expression == b.expression
                        && a.expression.bits() == 8
                        && c.expression(z.expression).constant == [u64::from(byte)])
            );
        }
    }
    for (id, count) in [(arithmetic::signextend::ID, 4), (arithmetic::clz::ID, 3)] {
        faults(id);
        path(id, &[false, false], NEXT, (count, count));
    }
}

#[test]
fn product_and_modular_paths_use_only_the_required_full_width_ports() {
    let check = |id, choices: &[bool], ordinary, products| {
        let c = path(id, choices, NEXT, (ordinary + products, ordinary));
        let mut count = 0;
        for tuple in &c.permutation[0].tuples {
            if tuple[0].expression.bits() == 64 {
                assert!(
                    tuple
                        .iter()
                        .map(|x| x.expression.bits())
                        .eq([64, 64, 512, 512])
                );
                assert_eq!(c.expression(tuple[0].expression).constant, [0]);
                assert_eq!(
                    c.expression(tuple[1].expression).constant,
                    [OPCODES.len() as u64]
                );
                count += 1;
            }
        }
        assert_eq!(count, products);
    };
    let product = arithmetic::product::ID;
    faults(product);
    let ops = &[0x02, 0x04, 0x05, 0x06, 0x07];
    for &op in ops {
        let mut route = choices(ops, op);
        if op != 0x02 {
            route.push(true);
            check(product, &route, 4, 0);
            *route.last_mut().unwrap() = false;
        }
        check(product, &route, 4, 1);
    }
    let modular = arithmetic::modular::ID;
    faults(modular);
    check(modular, &[false, false, true], 5, 0);
    check(modular, &[false, false, false, false], 5, 1);
    check(modular, &[false, false, false, true, false], 5, 2);
    check(modular, &[false, false, false, true, true], 5, 3);
}

#[test]
fn exp_charges_after_reading_the_exponent_and_recurses_on_one_shared_id() {
    let exp = arithmetic::exp::ID;
    path(exp, &[true], FAULT, (1, 1));
    path(exp, &[false, true], FAULT, (3, 3));
    path(exp, &[false, false, true], NEXT, (4, 4));
    let c = path(exp, &[false, false, false], NEXT, (5, 4));
    let check_power = |c: &BuiltComponent, side: usize, index: usize| {
        let call = &c.permutation[side].tuples[index];
        assert!(
            call.iter()
                .map(|x| x.expression.bits())
                .eq([8, 64, 256, 256, 8, 256])
        );
        assert_eq!(
            c.expression(call[0].expression).constant,
            [u64::from(Evm::CALL_TAG)]
        );
        assert_eq!(c.expression(call[1].expression).constant, [261]);
    };
    check_power(&c, 0, 2);
    let power = |route: &[bool]| {
        PREVIEW
            .target(arithmetic::power::ID)
            .preview(&Inspect::default(), route)
            .unwrap()
    };
    let leaf = power(&[true]);
    check_power(&leaf, 1, 0);
    assert!(leaf.permutation[0].tuples.is_empty());
    let receipt = &leaf.permutation[1].tuples[0];
    assert_eq!(receipt[2].expression, receipt[5].expression); // returns the base
    // Force a terminal hint. Every exponent bit and every count bit is bound.
    let inputs: Vec<_> = leaf.witnesses().collect();
    assert_eq!(inputs.len(), 3);
    let mut w = vec![0; leaf.witness.stride_words];
    let one = leaf.witness.bit_offset(inputs[1].location, 0);
    w[one / 64] = 1 << (one % 64);
    assert!(leaf.satisfies(&w));
    for input in &inputs[1..] {
        for bit in 0..input.expression.bits() {
            let pos = leaf.witness.bit_offset(input.location, bit);
            w[pos / 64] ^= 1 << (pos % 64);
            assert!(!leaf.satisfies(&w));
            w[pos / 64] ^= 1 << (pos % 64);
        }
    }
    for odd in [false, true] {
        let c = power(&[false, odd]);
        check_power(&c, 1, 0);
        check_power(&c, 0, 0);
        let calls = &c.permutation[0].tuples;
        assert_eq!(calls.len(), 2 + usize::from(odd));
        for call in &calls[1..] {
            assert_eq!(
                c.expression(call[1].expression).constant,
                [OPCODES.len() as u64]
            );
        }
    }
}

#[test]
fn stack_control_and_transient_storage() {
    path(opcodes::stop::ID, &[], STOP, (1, 1));
    path(opcodes::invalid::ID, &[], FAULT, (1, 1));
    path(opcodes::jumpdest::ID, &[false], NEXT, (1, 1));
    path(opcodes::jumpdest::ID, &[true], FAULT, (1, 1));
    for (id, count) in [
        (opcodes::pop::ID, 2),
        (opcodes::swap::ID, 5),
        (opcodes::tload::ID, 5),
    ] {
        faults(id);
        path(id, &[false, false], NEXT, (count, count));
    }
    faults(opcodes::dup::ID);
    path(opcodes::dup::ID, &[false, false, true], FAULT, (1, 1));
    path(opcodes::dup::ID, &[false, false, false], NEXT, (3, 3));
    faults(opcodes::tstore::ID);
    path(opcodes::tstore::ID, &[false, false, true], FAULT, (1, 1));
    path(opcodes::tstore::ID, &[false, false, false], NEXT, (7, 6));
}

#[test]
fn byte_accesses_include_implicit_helper_decisions() {
    for id in [
        opcodes::mload::ID,
        opcodes::store::ID,
        opcodes::calldata_load::ID,
    ] {
        faults(id);
    }
    let mload = opcodes::mload::ID;
    let store = opcodes::store::ID;
    let input = opcodes::calldata_load::ID;
    path(mload, &[false, false, false], FAULT, (2, 2));
    path(input, &[false, false, false], NEXT, (4, 4));
    for aligned in [true, false] {
        let n = if aligned { 4 } else { 5 };
        path(mload, &[false, false, true, aligned], NEXT, (n, n));
        path(store, &[false, false, false, true, aligned], NEXT, (n, n));
        let n = if aligned { 6 } else { 8 };
        path(input, &[false, false, true, !aligned], NEXT, (n, n));
    }
    path(store, &[false, false, true, true], NEXT, (4, 4));
    path(opcodes::finish::ID, &[true], FAULT, (1, 1));
    for bit in [true, false] {
        path(store, &[false, false, bit, false], FAULT, (3, 3));
        path(opcodes::finish::ID, &[false, bit, false], FAULT, (3, 3));
        path(
            opcodes::finish::ID,
            &[false, bit, true],
            if bit { REVERT } else { STOP },
            (3, 3),
        );
    }
}
