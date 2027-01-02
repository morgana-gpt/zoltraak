//! CREATE and CREATE2 keep attempt effects in the caller. Account
//! construction and runtime-code deposit are both inside the child mark.
use super::*;
use crate::{
    FrameInfo, MemoryRange,
    account::{Account, BALANCE, CODE_HASH, CREATION_TX, NONCE, PRESENT, empty_code_hash},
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
    let exhausted = equals(b, nonce, max);
    let open = b.apply(not, exhausted);
    b.and(ok, open)
}

impl<C: Config> Context<'_, '_, C> {
    /// A collision burns the forwarded gas, but the caller keeps these
    /// effects. Its own caller can still revert them.
    pub fn creation_attempt(&mut self, sender: Account, destination: Wire) {
        self.touch_account(destination);
        let one = self.b.literal(1);
        let next = sender.nonce.checked_add(self.b, one);
        self.set_account_field(sender.address, NONCE, next);
    }

    /// Invoke after entering the creation frame. Existing balance is
    /// preserved. Namespace selection is journaled with the account writes.
    pub fn initialize_created(&mut self, destination: Account) {
        let info = self.frame_info();
        destination
            .address
            .assert_equal(self.b, self.b.typed(info.account));
        let available = destination.deployable(self.b);
        require(self.b, available);
        // An earlier deletion left an empty fresh trie. The marker must
        // predate this transaction, even for a second deployment in a block.
        let marker = self.creation_tx(info.account);
        before(self.b, marker, self.hot().transaction());
        let caller = self.b.typed(info.caller);
        let account = self.b.typed(info.account);
        let value = self.b.typed(info.value);
        let original = self.account_field(caller, BALANCE);
        let balance = original.checked_sub(self.b, value);
        let total = destination.balance.checked_add(self.b, value);
        self.set_account_field(caller, BALANCE, balance);
        self.set_account_field(account, BALANCE, total);
        let one = self.b.literal(1);
        let nonce = self.b.literal(1);
        let empty = empty_code_hash(self.b);
        self.set_account_field(account, PRESENT, one);
        self.set_account_field(account, NONCE, nonce);
        self.set_account_field(account, CODE_HASH, self.b.typed(empty));
        self.set_account_field(account, CREATION_TX, self.hot.clock.tx);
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
        (image, equals(self.b, byte, forbidden))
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
        let owner = self.frame_account();
        self.set_account_field(self.b.typed(owner), CODE_HASH, self.b.typed(image.digest));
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
    let [amount, offset, size] = ctx.pop_at_dispatch();
    let salt = salted.then(|| ctx.pop_operand_at_dispatch());
    let max = ctx.b.constant(256, &[49152, 0, 0, 0]);
    let (_, too_long) = overflowing_sub(ctx.b, max, size);
    if ctx.b.branch(too_long) || !ctx.try_charge_words(size, if salted { 8 } else { 2 }) {
        return ctx.exit(Outcome::Fault);
    }
    let Some(range) = ctx.try_memory_range(offset, size) else {
        return ctx.exit(Outcome::Fault);
    };
    let init = ctx.load_memory_code(range);
    let owner = ctx.frame_account();
    let sender = ctx.account(owner);
    let ok = eligible(
        ctx.b,
        ctx.hot().depth(),
        sender.balance.untyped(),
        amount,
        sender.nonce.untyped(),
    );
    if !ctx.b.branch(ok) {
        ctx.call_without_child(false);
        return ctx.next();
    }
    let address = creation_address(
        ctx.b,
        owner,
        sender.nonce.untyped(),
        salt.map(|s| (s, init.digest)),
    );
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
