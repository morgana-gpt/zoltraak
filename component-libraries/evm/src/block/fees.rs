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
    pub max_gas: Bits<64>,
    pub target_gas: Bits<64>,
    pub fraction: Bits<64>,
}

impl Schedule {
    pub fn mainnet(b: &mut Builder<impl Config>, time: Bits<64>) -> Self {
        let [osaka, first, second] = [OSAKA, BPO1, BPO2].map(|t| b.literal(t));
        osaka.assert_le(b, time);
        let (_, early) = time.overflowing_sub(b, first);
        let (_, middle) = time.overflowing_sub(b, second);
        let mut pick = |values: [u64; 3]| {
            let [a, c, d] = values.map(|v| b.literal(v));
            let later = middle.select(b, c, d);
            early.select(b, a, later)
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
        excess: Bits<64>,
    ) -> Bits<256> {
        let b = call.clock().b;
        let initial = Series {
            scale: self.fraction,
            excess,
            divisor: self.fraction,
            term: self.fraction.zero_extend(b),
            sum: b.literal(0),
        };
        call.call_tail_record(id!(series), initial)
    }

    pub fn excess<'cfg, C: CallConvention + 'cfg>(
        &self,
        call: &mut impl Clock<'cfg, C>,
        parent: &Header,
    ) -> Bits<64> {
        let b = call.clock().b;
        let combined = parent.excess.checked_add(b, parent.blob_used);
        let (over, below) = combined.overflowing_sub(b, self.target_gas);
        if below.branch(b) {
            return b.literal(0);
        }
        let price = self.blob_price(call, parent.excess);
        let b = call.clock().b;
        let blob_cost = price.pad_low::<260>(b);
        let base = parent.base_fee.zero_extend(b);
        let (_, reserve) = blob_cost.overflowing_sub(b, base);
        // All three mainnet schedules have (max - target) / max = 1/3.
        let used = parent.blob_used.zero_extend::<256>(b);
        let three = b.literal(3);
        let (portion, _) = divide(b, used, three);
        let portion = portion.checked_narrow(b);
        let limited = parent.excess.checked_add(b, portion);
        reserve.select(b, limited, over)
    }
}

// These divisions all have a one-word quotient. In the series the
// remainder of the upper division bounds the next 512-bit dividend.
fn divide<const N: usize>(
    b: &mut Builder<impl Config>,
    n: Bits<N>,
    d: Bits<256>,
) -> (Bits<256>, Bits<256>) {
    const { assert!(N >= 256 && N <= 512) }
    let (q, r) = div_rem(b, n.untyped(), d.untyped());
    (b.typed(q), b.typed(r))
}

#[derive(Lanes)]
struct Series {
    scale: Bits<64>,
    excess: Bits<64>,
    divisor: Bits<64>,
    term: Bits<320>,
    sum: Bits<320>,
}

// Accumulate the integer Taylor series until the next truncated term
// vanishes. The scale factor needs up to 24 bits beyond a 256-bit price.
#[component(wtns_inputs=crate::tail_only::<Series>())]
pub fn series(b: &mut Builder) {
    let mut state: Series = b.input_lanes(0);
    state.sum = state.sum.checked_add(b, state.term);
    let (lo, hi) = state.term.split::<256, 64>(b);
    let x = state.excess.zero_extend::<256>(b);
    let d = state.divisor.zero_extend(b);
    let (low, carry) = b.mul256(id!(mul256), lo.untyped(), x.untyped());
    let carry = b.typed::<256>(carry);
    let small = hi.is_zero(b);
    let (upper, remainder) = if small.branch(b) {
        divide(b, carry, d)
    } else {
        let hi = hi.zero_extend::<256>(b);
        let (extra, overflow) = b.mul256(id!(mul256), hi.untyped(), x.untyped());
        let blank = b.literal(0);
        b.typed::<256>(overflow).assert_equal(b, blank);
        let top = b.typed(extra).checked_add(b, carry);
        divide(b, top, d)
    };
    let upper = upper.checked_narrow::<64>(b);
    let dividend = b.typed::<256>(low).join::<256, 512>(b, remainder);
    let (lower, _) = divide(b, dividend, d);
    state.term = lower.join(b, upper);
    let more = state.term.is_zero(b).not(b);
    state.divisor = state.divisor.checked_add(b, state.scale);
    TailOnly::receive(b).finish_record::<Bits<256>>(more, state, id!(price));
}

#[component(wtns_inputs=crate::tail_only::<Series>())]
pub fn price(b: &mut Builder) {
    let state: Series = b.input_lanes(0);
    let d = state.scale.zero_extend(b);
    let (q, _) = divide(b, state.sum, d);
    TailOnly::receive(b).reply([q.untyped()]);
}

fn difference(b: &mut Builder<impl Config>, x: Bits<64>, y: Bits<64>) -> (Bits<64>, Bits<1>) {
    let (d, less) = x.overflowing_sub(b, y);
    let (neg, _) = y.overflowing_sub(b, x);
    (less.select(b, neg, d), less)
}

#[derive(Lanes)]
pub(super) struct BaseFee {
    pub limit: Bits<64>,
    pub used: Bits<64>,
    pub price: Bits<256>,
    pub child: Bits<64>,
}

#[component(wtns_inputs=BaseFee::widths())]
pub fn base(b: &mut Builder) {
    let BaseFee {
        limit,
        used,
        price,
        child,
    } = b.input_lanes(0);
    let min = b.literal(5000);
    let max = b.literal(i64::MAX as u64);
    min.assert_le(b, child);
    child.assert_le(b, max);
    min.assert_le(b, limit);
    limit.assert_le(b, max);
    used.assert_le(b, limit);
    let bound = limit.shift_down(b, 10);
    let (movement, _) = difference(b, limit, child);
    movement.assert_lt(b, bound);
    let target = limit.shift_down(b, 1);
    let (distance, above) = difference(b, target, used);
    let gas = distance.zero_extend::<256>(b);
    let denom = target.zero_extend::<256>(b);
    let divisor = denom.shift_up(b, 3);
    let (low, high) = b.mul256(id!(mul256), price.untyped(), gas.untyped());
    let product = b.typed::<256>(low).join::<256, 512>(b, b.typed(high));
    let (change, _) = divide(b, product, divisor);
    let fee = if above.branch(b) {
        let tiny = change.is_zero(b);
        let one = b.literal(1);
        let increment = tiny.select(b, one, change);
        price.checked_add(b, increment)
    } else {
        price.checked_sub(b, change)
    };
    b.wtns_return([fee.untyped()]);
}
