//! CALL-family entry. Accesses and gas charges belong to the caller.
//! Value transfer is journaled only after the child checkpoint exists.
use super::*;
use crate::{
    Bits, FrameInfo, Precompile,
    account::{Account, BALANCE},
};
use rcs::dsl::build::{helpers::equals, primitives::not};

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
        if self == Self::Delegate {
            parent
        } else {
            self.direct_child(
                b,
                parent.account,
                parent.read_only,
                b.typed(destination),
                b.typed(amount),
            )
        }
    }

    // Only DELEGATECALL carries the previous caller and value into the
    // child. The other three calls use just the current account.
    fn direct_child(
        self,
        b: &mut Builder<impl Config>,
        account: Bits<160>,
        read_only: Bits<1>,
        destination: Bits<160>,
        amount: Bits<256>,
    ) -> FrameInfo {
        debug_assert!(self != Self::Delegate);
        let is_static = self == Self::Static;
        FrameInfo {
            account: if self == Self::CallCode {
                account
            } else {
                destination
            },
            caller: account,
            value: if is_static { b.literal(0) } else { amount },
            read_only: if is_static { b.literal(1) } else { read_only },
        }
    }
}

#[derive(Clone, Copy)]
pub enum Execution {
    Bytecode(Wire),
    Precompile(Wire),
    Empty,
}

enum DelegationAccess {
    Charge,
    Warm,
}

impl<C: OpcodeRunner> Context<'_, '_, C> {
    /// Resolve a paid destination once. Return None only if the additional
    /// delegated access is unaffordable. The original account stays unchanged.
    pub fn resolve_call_code(&mut self, destination: Account) -> Option<Execution> {
        self.resolve_code(destination, DelegationAccess::Charge)
    }

    /// Transactions and system calls warm the delegation target without
    /// charging the CALL access fee. Resolution cannot run out of gas.
    pub(crate) fn resolve_root_code(&mut self, destination: Account) -> Execution {
        self.resolve_code(destination, DelegationAccess::Warm)
            .expect("root resolution has no CALL surcharge")
    }

    fn resolve_code(
        &mut self,
        destination: Account,
        access: DelegationAccess,
    ) -> Option<Execution> {
        let (direct, handler) = Precompile::dispatch(self.b, destination.address.untyped());
        if self.b.branch(direct) {
            return Some(Execution::Precompile(handler));
        }
        let Some(image) = destination.code().load(self) else {
            return Some(Execution::Empty);
        };
        let (is_delegated, target) = self.delegation(image.id);
        if !self.b.branch(is_delegated) {
            return Some(Execution::Bytecode(image.id));
        }
        match access {
            DelegationAccess::Charge => {
                if !self.charge_access(target) {
                    return None;
                }
            }
            DelegationAccess::Warm => {
                self.touch_account(target);
            }
        }
        let (precompile, _) = Precompile::dispatch(self.b, target);
        if self.b.branch(precompile) {
            return Some(Execution::Empty);
        }
        // Follow exactly one hop, even if the target stores another indicator.
        let other = self.account(target);
        Some(match other.code().load(self) {
            Some(image) => Execution::Bytecode(image.id),
            None => Execution::Empty,
        })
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
    let [requested, address] = ctx.pop_at_dispatch();
    let address = ctx.b.apply(split, (address, 160)).0;
    let amount = if kind.takes_value() {
        ctx.pop_operand_at_dispatch()
    } else {
        zero(ctx.b, 256)
    };
    let [start, size, dst, len] = ctx.pop_at_dispatch();
    let empty = is_zero(ctx.b, amount);
    let pays = ctx.b.apply(not, empty);
    if kind == Kind::Call {
        let prohibited = ctx.b.and(ctx.hot().read_only(), pays);
        if ctx.b.branch(prohibited) {
            return ctx.exit(Outcome::Fault);
        }
    }
    let Some([input, output]) = ctx.try_call_ranges(start, size, dst, len) else {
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
    // The operand and account reads have not touched this frame's
    // immutable fields since dispatch, so this step is fresh for them.
    let caller = kind.takes_value().then(|| ctx.account_at_current_step());
    let funds = if let Some(account) = caller {
        ctx.account_field(ctx.b.typed(account), BALANCE).untyped()
    } else {
        zero(ctx.b, 256)
    };
    let ok = gas::can_enter(ctx.b, ctx.hot().depth(), funds, amount);
    if !ctx.b.branch(ok) {
        ctx.charge(budget.debit);
        ctx.hot.gas = ctx.hot.gas.checked_add(ctx.b, ctx.b.typed(budget.grant));
        ctx.call_without_child(false);
        return ctx.next();
    }

    let child = if kind == Kind::Delegate {
        ctx.info_at_current_step()
    } else {
        let caller = caller.unwrap_or_else(|| ctx.account_at_current_step());
        kind.direct_child(
            ctx.b,
            ctx.b.typed(caller),
            ctx.hot.read_only,
            account.address,
            ctx.b.typed(amount),
        )
    };
    let code = match execution {
        Execution::Bytecode(id) => id,
        _ => zero(ctx.b, 32),
    };
    ctx.enter_call(code, budget, child, input, output);
    if kind == Kind::Call {
        let alias = equals(ctx.b, address, child.caller.untyped());
        let distinct = ctx.b.apply(not, alias);
        let transfer = ctx.b.and(distinct, pays);
        if ctx.b.branch(transfer) {
            ctx.transfer_call_value(child.caller.untyped(), account, amount);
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
