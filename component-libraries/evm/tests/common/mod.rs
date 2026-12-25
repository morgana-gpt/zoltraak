use evm::{Context, DataKind, Evm, MemoryRange, OpcodeRunner, Outcome};
use rcs::dsl::build::*;

pub struct Fixture;

impl Config for Fixture {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

impl CallConvention for Fixture {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[AffineUN]) -> AffineUN {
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

// Test continuations consume the authenticated handoffs. No bytecode fixture.
#[component(wtns_inputs = evm::HOT_WIDTHS)]
fn fetch(b: &mut Builder<Fixture>) {
    b.wtns_return([]);
}

#[component(wtns_inputs = evm::HOT_WIDTHS)]
fn fault(b: &mut Builder<Fixture>) {
    b.wtns_return([]);
}

#[component(wtns_inputs = evm::HOT_WIDTHS)]
fn success(b: &mut Builder<Fixture>) {
    b.wtns_return([]);
}

#[component(wtns_inputs = evm::HOT_WIDTHS)]
fn reverted(b: &mut Builder<Fixture>) {
    b.wtns_return([]);
}

component_registry!(pub RUNNER: [fetch = 256, fault = 257, success = 258, reverted = 259]);

impl OpcodeRunner for Fixture {
    fn precompile_id(_: &mut Builder<Self>, _: evm::Precompile) -> AffineUN {
        unreachable!("no CALL handlers in this isolated registry")
    }
    fn next_at(mut ctx: Context<Self>, pc: AffineUN) {
        let opcode = ctx.hot().opcode();
        ctx.set_instruction(pc, opcode);
        ctx.dispatch(id!(fetch));
    }

    fn exit(ctx: Context<Self>, outcome: Outcome, output: Option<MemoryRange>) {
        if let Some(bytes) = output {
            assert_ne!(outcome, Outcome::Fault);
            assert_eq!((bytes.offset().bits(), bytes.byte_len().bits()), (256, 256));
        }
        let target = match outcome {
            Outcome::Fault => id!(fault),
            Outcome::Success => id!(success),
            Outcome::Revert => id!(reverted),
        };
        ctx.dispatch(target);
    }

    fn data_bounds(ctx: &mut Context<Self>, _: DataKind) -> (AffineUN, AffineUN) {
        (ctx.b.constant(32, &[31]), ctx.b.constant(32, &[32]))
    }
}
