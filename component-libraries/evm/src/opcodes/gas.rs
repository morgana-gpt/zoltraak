//! Pure Osaka instruction costs. The runner authenticates access history
//! and transaction-start values. These calculations perform no state access.
use crate::{Wire, bytes::is_zero, channels::width};
use rcs::dsl::build::{
    Builder, Config,
    helpers::{checked_add, overflowing_sub, select},
    primitives::{not, sign_ext_high, xor, zero_ext_high},
    scoped,
};

fn same(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> Wire {
    let diff = b.apply(xor, (width(x, 256), width(y, 256)));
    is_zero(b, diff)
}

fn amount(b: &mut Builder<impl Config>, n: i16) -> Wire {
    b.constant(16, &[n as u16 as u64])
}

pub fn sload(b: &mut Builder<impl Config>, warm: Wire) -> Wire {
    let hit = b.constant(32, &[100]);
    let miss = b.constant(32, &[2100]);
    select(b, warm, hit, miss)
}

/// EIP-2200 sentry. Check before touching storage even for a no-op write.
pub fn below_sstore_sentry(b: &mut Builder<impl Config>, remaining: Wire) -> Wire {
    let minimum = b.constant(32, &[2301]);
    overflowing_sub(b, width(remaining, 32), minimum).1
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
    let unchanged = same(b, current, new);
    let clean = same(b, original, current);
    let restored = same(b, original, new);
    let original_zero = is_zero(b, original);
    let current_zero = is_zero(b, current);
    let new_zero = is_zero(b, new);

    let zero = amount(b, 0);
    let access = amount(b, 100);
    let set = amount(b, 20000);
    let reset = amount(b, 2900);
    let cold = amount(b, 2100);
    let surcharge = select(b, warm, zero, cold);
    let first_change = select(b, original_zero, set, reset);
    let changed = b.apply(not, unchanged);
    let fresh = b.and(clean, changed);
    let base = select(b, fresh, first_change, access);
    let debit = checked_add(b, base, surcharge);

    // Restoring a nonzero value after a clear combines -4800 and +2800.
    // Encode the mutually exclusive totals directly, without signed carries.
    let clear = amount(b, 4800);
    let undo_clear = amount(b, -4800);
    let undo_reset = amount(b, 2800);
    let restore_cleared = amount(b, -2000);
    let restore_empty = amount(b, 19900);
    let from_zero = select(b, restored, restore_cleared, undo_clear);
    let from_value = select(b, restored, undo_reset, zero);
    let from_value = select(b, new_zero, clear, from_value);
    let existing = select(b, current_zero, from_zero, from_value);
    let empty = select(b, restored, restore_empty, zero);
    let delta = select(b, original_zero, empty, existing);
    let delta = select(b, unchanged, zero, delta);
    (
        b.apply(zero_ext_high, (debit, 32)),
        b.apply(sign_ext_high, (delta, 32)),
    )
}
