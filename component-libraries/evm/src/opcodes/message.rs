//! CALL-family entry. Accesses and gas charges belong to the caller.
//! Value transfer is journaled only after the child checkpoint exists.
use super::*;
use crate::{
    FrameInfo, Precompile,
    account::{Account, same},
    bytes::is_zero,
};
use rcs::dsl::build::primitives::not;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Call,
    CallCode,
    Delegate,
    Static,
}

impl Kind {
    fn takes_value(self) -> bool {
        matches!(self, Self::Call | Self::CallCode)
    }

    pub fn child(
        self,
        b: &mut Builder<impl Config>,
        parent: FrameInfo,
        destination: Wire,
        amount: Wire,
    ) -> FrameInfo {
        let mut child = FrameInfo {
            account: destination,
            caller: parent.account,
            value: amount,
            read_only: parent.read_only,
        };
        match self {
            Self::Call => (),
            Self::CallCode => child.account = parent.account,
            Self::Delegate => child = parent,
            Self::Static => {
                child.value = zero(b, 256);
                child.read_only = b.constant(1, &[1]);
            }
        }
        child
    }
}

#[derive(Clone, Copy)]
pub enum Execution {
    Bytecode(Wire),
    Precompile(Wire),
    Empty,
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    /// Resolve a paid destination once. Return None only if the additional
    /// delegated access is unaffordable. The original account stays unchanged.
    pub fn resolve_call_code(&mut self, destination: Account) -> Option<Execution> {
        self.resolve_code(destination, true)
    }

    pub(crate) fn resolve_code(&mut self, destination: Account, charge: bool) -> Option<Execution> {
        let (direct, handler) = Precompile::dispatch(self.b, destination.address);
        if self.b.branch(direct) {
            return Some(Execution::Precompile(handler));
        }
        let empty = destination.empty_code(self.b);
        if self.b.branch(empty) {
            return Some(Execution::Empty);
        }
        let image = self.load_advised_code(destination.code_hash);
        let (is_delegated, target) = self.delegation(image.id);
        if !self.b.branch(is_delegated) {
            return Some(Execution::Bytecode(image.id));
        }
        if charge {
            if !self.charge_access(target) {
                return None;
            }
        } else {
            // A transaction warms the delegation target without a CALL charge.
            self.touch_account(target);
        }
        let (precompile, _) = Precompile::dispatch(self.b, target);
        if self.b.branch(precompile) {
            return Some(Execution::Empty);
        }
        let other = self.account(target);
        let empty = other.empty_code(self.b);
        if self.b.branch(empty) {
            return Some(Execution::Empty);
        }
        let image = self.load_advised_code(other.code_hash);
        Some(Execution::Bytecode(image.id))
    }
}

#[opcode]
pub fn call(ctx: Context) -> Handoff {
    invoke(ctx, Kind::Call)
}
#[opcode]
pub fn callcode(ctx: Context) -> Handoff {
    invoke(ctx, Kind::CallCode)
}
#[opcode]
pub fn delegatecall(ctx: Context) -> Handoff {
    invoke(ctx, Kind::Delegate)
}
#[opcode]
pub fn staticcall(ctx: Context) -> Handoff {
    invoke(ctx, Kind::Static)
}

fn invoke(mut ctx: Context<impl OpcodeRunner>, kind: Kind) -> Handoff {
    if ctx.stack_underflow(if kind.takes_value() { 7 } else { 6 }) {
        return ctx.exit(Outcome::Fault);
    }
    let requested = ctx.pop();
    let address = ctx.pop();
    let address = ctx.b.apply(split, (address, 160)).0;
    let amount = if kind.takes_value() {
        ctx.pop()
    } else {
        zero(ctx.b, 256)
    };
    let [start, size, dst, len] = std::array::from_fn(|_| ctx.pop());
    let empty = is_zero(ctx.b, amount);
    let pays = ctx.b.apply(not, empty);
    if kind == Kind::Call {
        let prohibited = ctx.b.and(ctx.hot().read_only(), pays);
        if ctx.b.branch(prohibited) {
            return ctx.exit(Outcome::Fault);
        }
    }
    let Some(input) = ctx.try_memory_range(start, size) else {
        return ctx.exit(Outcome::Fault);
    };
    let Some(output) = ctx.try_memory_range(dst, len) else {
        return ctx.exit(Outcome::Fault);
    };
    if !ctx.charge_access(address) {
        return ctx.exit(Outcome::Fault);
    }
    let account = ctx.account(address);
    let Some(execution) = ctx.resolve_call_code(account) else {
        return ctx.exit(Outcome::Fault);
    };
    if kind.takes_value() {
        let new = if kind == Kind::Call {
            account.dead(ctx.b)
        } else {
            zero(ctx.b, 1)
        };
        let cost = gas::value_cost(ctx.b, pays, new);
        if !ctx.try_charge(cost) {
            return ctx.exit(Outcome::Fault);
        }
    }
    let budget = gas::forward(ctx.b, ctx.hot().gas(), requested, pays);
    let parent = ctx.frame_info();
    let funds = if kind.takes_value() {
        ctx.field(parent.account, 2)
    } else {
        zero(ctx.b, 256)
    };
    let ok = gas::can_enter(ctx.b, ctx.hot().depth(), funds, amount);
    if !ctx.b.branch(ok) {
        ctx.charge(budget.debit);
        ctx.hot.gas = checked_add(ctx.b, ctx.hot.gas, budget.grant);
        ctx.call_without_child(false);
        return ctx.next();
    }

    let child = kind.child(ctx.b, parent, address, amount);
    let code = match execution {
        Execution::Bytecode(id) => id,
        _ => zero(ctx.b, 32),
    };
    ctx.enter_call(code, budget, child, input, output);
    if kind == Kind::Call {
        let alias = same(ctx.b, address, parent.account);
        let distinct = ctx.b.apply(not, alias);
        let transfer = ctx.b.and(distinct, pays);
        if ctx.b.branch(transfer) {
            ctx.transfer_call_value(parent.account, account, amount);
        }
    }
    match execution {
        Execution::Bytecode(_) => {
            let pc = ctx.hot().pc();
            ctx.next_at(pc)
        }
        Execution::Precompile(id) => ctx.handoff(id),
        Execution::Empty => ctx.exit(Outcome::Success),
    }
}
