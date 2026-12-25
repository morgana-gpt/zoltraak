//! CREATE and CREATE2 keep attempt effects in the caller. Account
//! construction and runtime-code deposit are both inside the child mark.
use super::*;
use crate::{
    FrameInfo, MemoryRange,
    account::{Account, empty_code_hash, same},
    channels::*,
    trie::creation_address,
};
use rcs::dsl::build::{CallConvention, helpers::*, primitives::*};

pub fn eligible(
    b: &mut Builder<impl Config>,
    depth: Wire,
    balance: Wire,
    amount: Wire,
    nonce: Wire,
) -> Wire {
    let ok = gas::can_enter(b, depth, balance, amount);
    let max = b.constant(64, &[u64::MAX]);
    let exhausted = same(b, nonce, max);
    let open = b.apply(not, exhausted);
    b.and(ok, open)
}

impl<C: Config> Context<'_, '_, C> {
    /// A collision burns the forwarded gas, but the caller keeps these
    /// effects. Its own caller can still revert them.
    pub fn creation_attempt(&mut self, sender: Account, destination: Wire) {
        self.touch_account(destination);
        let next = bump(self.b, sender.nonce);
        self.update(sender.address, 1, next);
    }

    /// Invoke after entering the creation frame. Existing balance is
    /// preserved. Namespace selection is journaled with the account writes.
    pub fn initialize_created(&mut self, destination: Account) {
        let info = self.frame_info();
        equal(self.b, info.account, destination.address);
        let available = destination.deployable(self.b);
        require(self.b, available);
        // The fresh namespace is allocated once per address per block.
        // Its nonzero nonce precludes redeployment in this execution model.
        let marker = self.field(info.account, 4);
        let unset = zero(self.b, 256);
        equal(self.b, marker, unset);
        let original = self.field(info.caller, 2);
        let balance = checked_sub(self.b, original, info.value);
        let total = checked_add(self.b, destination.balance, info.value);
        self.update(info.caller, 2, balance);
        self.update(info.account, 2, total);
        let one = self.b.constant(1, &[1]);
        let nonce = self.b.constant(64, &[1]);
        let empty = empty_code_hash(self.b);
        self.update(info.account, 0, one);
        self.update(info.account, 1, nonce);
        self.update(info.account, 3, empty);
        self.update(info.account, 4, self.hot().transaction());
    }
}

/// Length is checked before narrowing. The deposit price is 200 units of
/// gas per byte of output, represented as 128 + 64 + 8.
pub fn deposit_quote(b: &mut Builder<impl Config>, len: Wire) -> (Wire, Wire) {
    let max = b.constant(256, &[24576, 0, 0, 0]);
    let (_, too_long) = overflowing_sub(b, max, width(len, 256));
    let low = b.apply(split, (len, 15)).0;
    let n = b.apply(zero_ext_high, (low, 32));
    let [a, c, d] = [7, 6, 3].map(|i| b.apply(shift_up, (n, i)));
    let sum = checked_add(b, a, c);
    (checked_add(b, sum, d), too_long)
}

impl<C: CallConvention> Context<'_, '_, C> {
    /// Check the first byte of the very image whose digest is deposited.
    /// Reads past the logical end of empty code yield zero.
    pub fn runtime_image(&mut self, range: MemoryRange) -> (crate::code::SealedImage, Wire) {
        use crate::CodeReader;
        let image = self.load_memory_code(range);
        let first = zero(self.b, 32);
        let byte = self.code_byte(image.id, first);
        let forbidden = self.b.constant(8, &[0xef]);
        (image, same(self.b, byte, forbidden))
    }

    /// Use as the deposit callback to finish_frame. A returned false turns
    /// creation into a fault before the child journal is retired.
    pub fn deposit_code(&mut self, output: Option<&MemoryRange>) -> bool
    where
        C: OpcodeRunner,
    {
        let (start, length) = if let Some(range) = output {
            let packed = range.pack(self);
            self.b.apply(split, (packed, 26))
        } else {
            let clear = zero(self.b, 26);
            (clear, clear)
        };
        let len = self.b.apply(zero_ext_high, (length, 256));
        let (fee, long) = deposit_quote(self.b, len);
        if self.b.branch(long) || !self.try_charge(fee) {
            return false;
        }
        let range = self.paid_range(start, length);
        let (image, bad) = self.runtime_image(range);
        if self.b.branch(bad) {
            return false;
        }
        let owner = self.frame_info().account;
        self.update(owner, 3, image.digest);
        true
    }
}

#[opcode]
pub fn create(ctx: Context) -> Handoff {
    invoke(ctx, false)
}
#[opcode]
pub fn create2(ctx: Context) -> Handoff {
    invoke(ctx, true)
}

fn invoke(mut ctx: Context<impl OpcodeRunner>, salted: bool) -> Handoff {
    if ctx.stack_underflow(if salted { 4 } else { 3 })
        || ctx.b.branch(ctx.hot().read_only())
        || !charge(&mut ctx, 32000)
    {
        return ctx.exit(Outcome::Fault);
    }
    let [amount, offset, size] = std::array::from_fn(|_| ctx.pop());
    let salt = salted.then(|| ctx.pop());
    let max = ctx.b.constant(256, &[49152, 0, 0, 0]);
    let (_, too_long) = overflowing_sub(ctx.b, max, size);
    if ctx.b.branch(too_long) || !ctx.try_charge_words(size, if salted { 8 } else { 2 }) {
        return ctx.exit(Outcome::Fault);
    }
    let Some(range) = ctx.try_memory_range(offset, size) else {
        return ctx.exit(Outcome::Fault);
    };
    let init = ctx.load_memory_code(range);
    let owner = ctx.frame_info().account;
    let sender = ctx.account(owner);
    let ok = eligible(
        ctx.b,
        ctx.hot().depth(),
        sender.balance,
        amount,
        sender.nonce,
    );
    if !ctx.b.branch(ok) {
        ctx.call_without_child(false);
        return ctx.next();
    }
    let address = creation_address(ctx.b, owner, sender.nonce, salt.map(|s| (s, init.digest)));
    let budget = gas::cap(ctx.b, ctx.hot().gas());
    ctx.creation_attempt(sender, address);
    let destination = ctx.account(address);
    let available = destination.deployable(ctx.b);
    if !ctx.b.branch(available) {
        ctx.charge(budget);
        ctx.call_without_child(false);
        return ctx.next();
    }
    let info = FrameInfo {
        account: address,
        caller: owner,
        value: amount,
        read_only: zero(ctx.b, 1),
    };
    ctx.enter_create(init.id, budget, info);
    ctx.initialize_created(destination);
    let pc = ctx.hot().pc();
    ctx.next_at(pc)
}
