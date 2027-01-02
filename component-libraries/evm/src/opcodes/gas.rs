//! Pure Osaka instruction costs. The runner authenticates access history
//! and transaction-start values. These calculations perform no state access.
use crate::{Bits, Wire, bytes::overflowing_word_count, channels::join_words, memory};
use rcs::dsl::build::{
    Builder, Config, Dag, U, Val, advice, component,
    helpers::{assert_equal, broadcast, is_zero, zero},
    primitives::split,
    scoped,
};

// Three gas per memory word, three gas per IDENTITY word, and three
// extra tokens per nonzero calldata byte. Widen before doubling.
pub(crate) fn triple<const N: usize, const OUT: usize>(
    b: &mut Builder<impl Config>,
    value: Bits<N>,
) -> Bits<OUT> {
    const { assert!(N + 2 <= OUT) }
    let wide = value.zero_extend::<OUT>(b);
    let twice = wide.shift_up(b, 1);
    wide.checked_add(b, twice)
}

fn amount(b: &mut Builder<impl Config>, n: i16) -> Bits<16> {
    b.literal(n as u16 as u64)
}

// A warm read costs 100 gas for both account and storage access.
fn read_cost(b: &mut Builder<impl Config>, warm: Bits<1>, cold: u64) -> Bits<32> {
    let hit = b.literal(100);
    let miss = b.literal(cold);
    warm.select(b, hit, miss)
}

pub fn sload(b: &mut Builder<impl Config>, warm: Wire) -> Wire {
    let warm = b.typed(warm);
    read_cost(b, warm, 2100).untyped()
}

/// EIP-2200 sentry. Check before touching storage even for a no-op write.
pub fn below_sstore_sentry(b: &mut Builder<impl Config>, remaining: Wire) -> Wire {
    let minimum = b.literal(2301);
    b.typed::<32>(remaining)
        .overflowing_sub(b, minimum)
        .1
        .untyped()
}

/// Return the immediate u32 charge and separate two's-complement i32 refund
/// adjustment. The refund can be negative in a child frame. Apply it only
/// on a successful write and let the transaction journal own rollback.
#[scoped]
pub fn sstore(
    b: &mut Builder,
    original: Wire,
    current: Wire,
    new: Wire,
    warm: Wire,
) -> (Wire, Wire) {
    let [original, current, new] = [original, current, new].map(|x| b.typed::<256>(x));
    let warm = b.typed::<1>(warm);
    let unchanged = current.equals(b, new);
    let clean = original.equals(b, current);
    let restored = original.equals(b, new);
    let original_zero = original.is_zero(b);
    let current_zero = current.is_zero(b);
    let new_zero = new.is_zero(b);

    let zero = amount(b, 0);
    let access = amount(b, 100);
    let set = amount(b, 20000);
    let reset = amount(b, 2900);
    let cold = amount(b, 2100);
    let surcharge = warm.select(b, zero, cold);
    let first_change = original_zero.select(b, set, reset);
    let changed = unchanged.not(b);
    let fresh = clean.and(b, changed);
    let base = fresh.select(b, first_change, access);
    let debit = base.checked_add(b, surcharge);

    // Restoring a nonzero value after a clear combines -4800 and +2800.
    // Encode the mutually exclusive totals directly, without signed carries.
    let clear = amount(b, 4800);
    let undo_clear = amount(b, -4800);
    let undo_reset = amount(b, 2800);
    let restore_cleared = amount(b, -2000);
    let restore_empty = amount(b, 19900);
    let from_zero = restored.select(b, restore_cleared, undo_clear);
    let from_value = restored.select(b, undo_reset, zero);
    let from_value = new_zero.select(b, clear, from_value);
    let existing = current_zero.select(b, from_zero, from_value);
    let empty = restored.select(b, restore_empty, zero);
    let delta = original_zero.select(b, empty, existing);
    let delta = unchanged.select(b, zero, delta);
    (
        debit.zero_extend::<32>(b).untyped(),
        delta.sign_extend::<32>(b).untyped(),
    )
}

// A 32-bit gas balance at a positive rate buys fewer than 2^32 words.
// On success the byte length is therefore strictly below 2^37.
pub(crate) const PAID_LENGTH_BITS: usize = 32 + 5;

/// Candidate balance and success bit for rate * ceil(len / 32).
/// Only use the balance on success.
pub fn words(b: &mut Builder<impl Config>, gas: Wire, len: Wire, rate: u32) -> (Wire, Wire) {
    let len = b.typed(len);
    let gas = b.typed(gas);
    if rate == 0 {
        return (gas.untyped(), b.constant(1, &[1]));
    }
    let charge = word_charge(b, gas, len, rate);
    (
        charge.remaining.untyped(),
        charge.errors.is_zero(b).untyped(),
    )
}

// Keep the high bits and both failures separate for a direct zero check.
// Only successful charges justify using the short length and balance.
pub(crate) struct WordCharge {
    pub bytes: Bits<PAID_LENGTH_BITS>,
    pub remaining: Bits<32>,
    pub errors: Bits<{ 256 - PAID_LENGTH_BITS + 2 }>,
}

pub(crate) fn word_charge(
    b: &mut Builder<impl Config>,
    gas: Bits<32>,
    len: Bits<256>,
    rate: u32,
) -> WordCharge {
    assert_ne!(rate, 0);
    let (bytes, high) = len.split::<PAID_LENGTH_BITS, { 256 - PAID_LENGTH_BITS }>(b);
    let (words, carry) = overflowing_word_count::<PAID_LENGTH_BITS, 32>(b, bytes);
    // Both factors fit in 32 bits. Rates 3 and 6 need one addition.
    let words = words.zero_extend::<64>(b);
    let mut fee = words;
    for bit in (0..rate.ilog2()).rev() {
        fee = fee.shift_up(b, 1);
        if rate & (1 << bit) != 0 {
            fee = fee.checked_add(b, words);
        }
    }
    let gas = gas.zero_extend::<64>(b);
    let (remaining, short) = gas.overflowing_sub(b, fee);
    let errors = join_words(b, &[high.untyped(), carry.untyped(), short.untyped()]);
    WordCharge {
        bytes,
        remaining: remaining.low(b),
        errors: b.typed(errors),
    }
}

// The low 26 bits suffice for expansion. Keep the discarded offset
// separate because a zero byte count ignores even a 256-bit address.
#[derive(Clone, Copy)]
pub(crate) struct MemoryRequest {
    pub offset: Bits<256>,
    pub needed: Bits<21>,
    pub nonempty: Bits<1>,
    high: Bits<230>,
    // A stack length and an already charged length have different excess widths.
    errors: Wire,
}

#[doc(hidden)]
#[advice(pure)]
pub fn fits_range<const N: usize>(prior: U<1>, nonempty: U<1>, high: U<230>, errors: U<N>) -> U<1> {
    let fits = prior.bit(0)
        && (!nonempty.bit(0) || high.words().iter().all(|&w| w == 0))
        && errors.words().as_ref().iter().all(|&w| w == 0);
    U::<1>::from_words([u64::from(fits)])
}

impl MemoryRequest {
    // Straight-line quotes and the rejected path need a validity bit.
    fn valid(&self, b: &mut Builder<impl Config>) -> Bits<1> {
        let outside = self.high.is_zero(b).not(b);
        let invalid = outside.and(b, self.nonempty);
        let errors = join_words(b, &[self.errors, invalid.untyped()]);
        let valid = is_zero(b, errors);
        b.typed(valid)
    }

    // One decision for a range, or for both CALL ranges plus the fee.
    // Success checks the high bits directly, without a carry chain.
    pub(crate) fn accept(
        b: &mut Builder<impl Config>,
        requests: &[Self],
        paid: Option<Bits<1>>,
    ) -> bool {
        let mut hint = Val::from(paid.unwrap_or_else(|| b.literal(1)));
        for r in requests {
            [hint] =
                fits_range::apply(b, [hint, r.nonempty.into(), r.high.into(), r.errors.into()]);
        }
        if b.decide(hint) {
            if let Some(paid) = paid {
                paid.require(b);
            }
            for r in requests {
                let mask = b.apply(broadcast, (r.nonempty.untyped(), 0, r.high.bits()));
                let clear = zero(b, r.high.bits());
                b.assert_and(mask, r.high.untyped(), clear);
                let clear = zero(b, r.errors.bits());
                assert_equal(b, r.errors, clear);
            }
            true
        } else {
            let mut valid = requests[0].valid(b);
            for r in &requests[1..] {
                let fits = r.valid(b);
                valid = valid.and(b, fits);
            }
            if let Some(paid) = paid {
                valid = valid.and(b, paid);
            }
            let no = b.literal(0);
            valid.assert_equal(b, no);
            false
        }
    }
}

pub(crate) fn memory_request(
    b: &mut Builder<impl Config>,
    offset: Wire,
    length: Wire,
) -> MemoryRequest {
    let (base, high) = b.typed::<256>(offset).split::<26, 230>(b);
    assert!(matches!(length.bits(), PAID_LENGTH_BITS | 256));
    let (len, excess) = b.apply(split, (length, 26));
    let len = b.typed::<26>(len);
    // Excess length bits always fail. A zero length ignores the entire offset.
    let empty = len.is_zero(b);
    let nonempty = empty.not(b);
    let clear = b.literal(0);
    let base = empty.select(b, clear, base);
    let (end, carry) = base.overflowing_add(b, len);
    let (needed, overflow) = overflowing_word_count(b, end);
    let errors = join_words(b, &[excess, carry.untyped(), overflow.untyped()]);
    let offset = base.zero_extend(b);
    MemoryRequest {
        offset,
        needed,
        nonempty,
        high,
        errors,
    }
}

/// Branch-free quote for straight-line components. Only use the normalized
/// offset, new extent and gas balance when the success bit is set.
pub fn expansion(
    b: &mut Builder<impl Config>,
    gas: Wire,
    old: Wire,
    offset: Wire,
    length: Wire,
) -> (Wire, Wire, Wire, Wire) {
    let request = memory_request(b, offset, length);
    let valid = request.valid(b);
    let MemoryRequest { offset, needed, .. } = request;
    let old = b.typed::<21>(old);
    let words = old.unsigned_max(b, needed);
    let fee = memory::cost_difference(b, old, words);
    let gas = b.typed(gas);
    let (remaining, short) = expansion_balance(b, gas, fee);
    let paid = short.not(b);
    let ok = valid.and(b, paid);
    (
        offset.untyped(),
        words.untyped(),
        remaining.untyped(),
        ok.untyped(),
    )
}

// CALL has two ranges. Quote their joint expansion once in a synchronous
// component so its three paths do not replicate the caller's dispatch tree.
#[component(wtns_inputs = [21, 21, 21])]
pub fn call_expansion(b: &mut Builder) {
    let [old, input, output] = std::array::from_fn(|i| b.typed::<21>(b.wtns_input(i)));
    let needed = input.unsigned_max(b, output);
    let (words, fee) = match memory::growth_fee(b, old, needed) {
        Some(fee) => (needed, fee),
        None => (old, b.literal(0)),
    };
    b.wtns_return([words.untyped(), fee.untyped()]);
}

// Only use the low 32 bits if the full 34-bit subtraction did not borrow.
pub(crate) fn expansion_balance(
    b: &mut Builder<impl Config>,
    gas: Bits<32>,
    fee: Bits<34>,
) -> (Bits<32>, Bits<1>) {
    let gas = gas.zero_extend::<34>(b);
    let (remaining, short) = gas.overflowing_sub(b, fee);
    (remaining.low(b), short)
}

/// EIP-2929 charges the destination and, independently, a delegation target.
pub fn access(b: &mut Builder<impl Config>, warm: Wire) -> Wire {
    let warm = b.typed(warm);
    read_cost(b, warm, 2600).untyped()
}

/// Only CALL can create a dead account. CALLCODE still pays for value.
pub fn value_cost(b: &mut Builder<impl Config>, value: Wire, dead: Wire) -> Wire {
    let value = b.typed::<1>(value);
    let dead = b.typed::<1>(dead);
    let fee = b.literal::<32>(9000);
    let create = b.literal(34000);
    let cost = dead.select(b, create, fee);
    let free = b.literal(0);
    value.select(b, cost, free).untyped()
}

pub fn cap(b: &mut Builder<impl Config>, gas: Wire) -> Wire {
    let gas = b.typed::<32>(gas);
    let reserve = gas.shift_down(b, 6);
    gas.checked_sub(b, reserve).untyped()
}

/// Compare at stack width before narrowing the capped debit. Stipend
/// belongs only to the child grant, including on an early failed attempt.
pub fn forward(
    b: &mut Builder<impl Config>,
    gas: Wire,
    requested: Wire,
    value: Wire,
) -> crate::Forwarded {
    let limit = cap(b, gas);
    let limit = b.typed::<32>(limit);
    let requested = b.typed::<256>(requested);
    let value = b.typed::<1>(value);
    let wide = limit.zero_extend(b);
    let (_, small) = requested.overflowing_sub(b, wide);
    let low = requested.low(b);
    let debit = small.select(b, low, limit);
    let stipend = b.literal(2300);
    let none = b.literal(0);
    let extra = value.select(b, stipend, none);
    let grant = debit.checked_add(b, extra);
    crate::Forwarded {
        debit: debit.untyped(),
        grant: grant.untyped(),
    }
}

/// The root is depth zero. At depth 1023 the next birth would overflow.
pub fn can_enter(b: &mut Builder<impl Config>, depth: Wire, balance: Wire, value: Wire) -> Wire {
    let depth = b.typed::<10>(depth);
    let balance = b.typed::<256>(balance);
    let value = b.typed::<256>(value);
    let one = b.literal(1);
    let (_, full) = depth.overflowing_add(b, one);
    let (_, short) = balance.overflowing_sub(b, value);
    let room = full.not(b);
    let enough = short.not(b);
    room.and(b, enough).untyped()
}

/// SELFDESTRUCT has no warm surcharge. A cold beneficiary pays 2600
/// in addition to the base fee. Only a funded transfer can open an account.
pub fn destruction(b: &mut Builder<impl Config>, warm: Wire, opening: Wire) -> Wire {
    let warm = b.typed::<1>(warm);
    let opening = b.typed::<1>(opening);
    let base = b.literal::<32>(5000);
    let cold = b.literal(7600);
    let charge = warm.select(b, base, cold);
    let create = b.literal(25000);
    let none = b.literal(0);
    let extra = opening.select(b, create, none);
    charge.checked_add(b, extra).untyped()
}
