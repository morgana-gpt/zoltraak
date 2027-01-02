//! Mainnet Osaka including the two timestamped blob-parameter updates.
//! The current block's schedule also prices the parent's excess when
//! testing the EIP-7918 reserve.
use super::*;
use crate::opcodes::division::div_rem;

component_registry!(pub FEES:[series,price,base]);

pub const OSAKA: u64 = 1_764_798_551;
pub const BPO1: u64 = 1_765_290_071;
pub const BPO2: u64 = 1_767_747_671;

pub struct Schedule {
    pub max_gas: Wire,
    pub target_gas: Wire,
    pub fraction: Wire,
}

impl Schedule {
    pub fn mainnet(b: &mut Builder<impl Config>, time: Wire) -> Self {
        let [osaka, first, second] = [OSAKA, BPO1, BPO2].map(|t| b.constant(64, &[t]));
        assert_le(b, osaka, time.expect_width(64));
        let (_, early) = overflowing_sub(b, time, first);
        let (_, middle) = overflowing_sub(b, time, second);
        let mut pick = |values: [u64; 3]| {
            let [a, c, d] = values.map(|v| b.constant(64, &[v]));
            let later = select(b, middle, c, d);
            select(b, early, a, later)
        };
        Self {
            max_gas: pick([9 << 17, 15 << 17, 21 << 17]),
            target_gas: pick([6 << 17, 10 << 17, 14 << 17]),
            fraction: pick([5007716, 8346193, 11684671]),
        }
    }

    pub fn blob_price<'cfg, C: CallConvention + 'cfg>(
        &self,
        call: &mut impl Clock<'cfg, C>,
        excess: Wire,
    ) -> Wire {
        let b = call.clock().b;
        let initial = b.apply(zero_ext_high, (self.fraction, 320));
        let empty = zero(b, 320);
        call.call_tail_only(
            id!(series),
            &[
                self.fraction,
                excess.expect_width(64),
                self.fraction,
                initial,
                empty,
            ],
            [256],
        )[0]
    }

    pub fn excess<'cfg, C: CallConvention + 'cfg>(
        &self,
        call: &mut impl Clock<'cfg, C>,
        parent: &Header,
    ) -> Wire {
        let b = call.clock().b;
        let combined = checked_add(b, parent.excess, parent.blob_used);
        let (over, below) = overflowing_sub(b, combined, self.target_gas);
        if b.branch(below) {
            return zero(b, 64);
        }
        let price = self.blob_price(call, parent.excess);
        let b = call.clock().b;
        let blob_cost = b.apply(zero_ext_low, (price, 260));
        let base = b.apply(zero_ext_high, (parent.base_fee, 260));
        let (_, reserve) = overflowing_sub(b, blob_cost, base);
        // All three mainnet schedules have (max - target) / max = 1/3.
        let used = b.apply(zero_ext_high, (parent.blob_used, 256));
        let three = b.constant(256, &[3, 0, 0, 0]);
        let (portion, _) = div_rem(b, used, three);
        let portion = checked_narrow(b, portion, 64);
        let limited = checked_add(b, parent.excess, portion);
        select(b, reserve, limited, over)
    }
}

const SERIES: [usize; 6] = [64, 64, 64, 320, 320, 64];

// Accumulate the integer Taylor series until the next truncated term
// vanishes. The scale factor needs up to 24 bits beyond a 256-bit price.
#[component(wtns_inputs=SERIES)]
pub fn series(b: &mut Builder) {
    let [scale, excess, divisor, term, sum] = std::array::from_fn(|i| b.wtns_input(i));
    let sum = checked_add(b, sum, term);
    let (lo, hi) = b.apply(split, (term, 256));
    let x = b.apply(zero_ext_high, (excess, 256));
    let d = b.apply(zero_ext_high, (divisor, 256));
    let (low, carry) = b.mul256(id!(mul256), lo, x);
    let small = is_zero(b, hi);
    let (upper, remainder) = if b.branch(small) {
        div_rem(b, carry, d)
    } else {
        let hi = b.apply(zero_ext_high, (hi, 256));
        let (extra, overflow) = b.mul256(id!(mul256), hi, x);
        let blank = zero(b, 256);
        assert_equal(b, overflow, blank);
        let top = checked_add(b, extra, carry);
        div_rem(b, top, d)
    };
    let upper = checked_narrow(b, upper, 64);
    let dividend = b.apply(join, (low, remainder));
    let (lower, _) = div_rem(b, dividend, d);
    let next = b.apply(join, (lower, upper));
    let done = is_zero(b, next);
    let more = b.apply(not, done);
    let denom = checked_add(b, divisor, scale);
    let args = [scale, excess, denom, next, sum];
    TailOnly::receive(b).finish_loop(more, &args, (id!(price), &args), [256]);
}

#[component(wtns_inputs=SERIES)]
pub fn price(b: &mut Builder) {
    let d = b.apply(zero_ext_high, (b.wtns_input(0), 256));
    let (q, _) = div_rem(b, b.wtns_input(4), d);
    TailOnly::receive(b).reply([q]);
}

fn difference(b: &mut Builder<impl Config>, x: Wire, y: Wire) -> (Wire, Wire) {
    let (d, less) = overflowing_sub(b, x, y);
    let (neg, _) = overflowing_sub(b, y, x);
    (select(b, less, neg, d), less)
}

#[component(wtns_inputs=[64,64,256,64])]
pub fn base(b: &mut Builder) {
    let [limit, used, price, child] = std::array::from_fn(|i| b.wtns_input(i));
    let min = b.constant(64, &[5000]);
    let max = b.constant(64, &[i64::MAX as u64]);
    assert_le(b, min, child);
    assert_le(b, child, max);
    assert_le(b, min, limit);
    assert_le(b, limit, max);
    assert_le(b, used, limit);
    let bound = b.apply(shift_down, (limit, 10));
    let (movement, _) = difference(b, limit, child);
    assert_lt(b, movement, bound);
    let target = b.apply(shift_down, (limit, 1));
    let (distance, above) = difference(b, target, used);
    let gas = b.apply(zero_ext_high, (distance, 256));
    let denom = b.apply(zero_ext_high, (target, 256));
    let divisor = b.apply(shift_up, (denom, 3));
    let (low, high) = b.mul256(id!(mul256), price, gas);
    let product = b.apply(join, (low, high));
    let (change, _) = div_rem(b, product, divisor);
    let fee = if b.branch(above) {
        let tiny = is_zero(b, change);
        let one = b.constant(256, &[1, 0, 0, 0]);
        let increment = select(b, tiny, one, change);
        checked_add(b, price, increment)
    } else {
        checked_sub(b, price, change)
    };
    b.wtns_return([fee]);
}
