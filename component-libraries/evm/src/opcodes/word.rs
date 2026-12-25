//! Reusable stack-word circuits. Arguments are in pop order, top first.
use super::stack_word;
use crate::{Wire, bytes::is_zero, channels::zero};
use rcs::dsl::build::{Builder, Config, U, advice, affine, helpers::*, primitives::*, scoped};

/// Comparing two's-complement integers is unsigned comparison after
/// toggling the high bit of each operand.
fn signed_key(b: &mut Builder<impl Config>, x: Wire) -> Wire {
    let bias = b.constant(256, &[0, 0, 0, 1 << 63]);
    b.apply(xor, (x, bias))
}

fn sar(b: &mut Builder<impl Config>, value: Wire, amount: Wire) -> Wire {
    let sign = b.apply(broadcast, (value, 255, 256));
    let positive = b.apply(xor, (value, sign));
    let shifted = shr(b, positive, amount);
    b.apply(xor, (shifted, sign))
}

// Select one of 32 lanes, starting at the least significant end. Each
// step halves the remaining word. The full tree costs 31 products per
// result bit for both the byte lookup and the sign-bit lookup.
#[scoped]
fn lane_at(b: &mut Builder, index: Wire, mut lanes: Wire) -> Wire {
    for bit in (0..5).rev() {
        let (low, high) = b.apply(split, (lanes, lanes.bits() / 2));
        let take_high = b.apply(broadcast, (index, bit, 1));
        lanes = select(b, take_high, high, low);
    }
    lanes
}

#[doc(hidden)]
#[affine]
pub fn byte_signs(value: U<256>) -> u32 {
    let mut signs = 0;
    for i in 0..32 {
        signs |= u32::from(value.bit(8 * i + 7)) << i;
    }
    signs
}

#[doc(hidden)]
#[affine]
pub fn byte_mask(flags: u32) -> U<256> {
    U::from_words(std::array::from_fn(|word| {
        u64::from_le_bytes(std::array::from_fn(|byte| {
            let bit = (flags >> (word * 8 + byte)) & 1;
            0u8.wrapping_sub(bit as u8)
        }))
    }))
}

#[scoped]
pub fn signextend(b: &mut Builder, index: Wire, value: Wire) -> Wire {
    let (lane, high) = b.apply(split, (index, 5));
    let valid = is_zero(b, high);
    let signs = b.apply(byte_signs, value);
    let sign = lane_at(b, lane, signs);
    let fill = b.apply(broadcast, (sign, 0, 256));

    // Shift one flag per byte. Only bytes strictly above the selected
    // byte change. Index 31 and out-of-range indices leave the word alone.
    let above_first = b.constant(32, &[0xffff_fffe]);
    let clear = zero(b, 32);
    let flags = select(b, valid, above_first, clear);
    let flags = shl(b, flags, lane);
    let mask = b.apply(byte_mask, flags);
    let delta = b.apply(xor, (value, fill));
    let change = b.and(mask, delta);
    b.apply(xor, (value, change))
}

#[scoped]
fn byte(b: &mut Builder, index: Wire, value: Wire) -> Wire {
    let (lane, high) = b.apply(split, (index, 5));
    let valid = is_zero(b, high);
    // BYTE numbers from the most significant end.
    let backwards = b.apply(not, lane);
    let result = lane_at(b, backwards, value);
    let empty = zero(b, 8);
    let result = select(b, valid, result, empty);
    stack_word(b, result)
}

/// ISZERO and NOT with a full stack-width result.
pub fn unary(b: &mut Builder<impl Config>, op: u8, x: Wire) -> Wire {
    match op {
        0x15 => {
            let bit = is_zero(b, x);
            stack_word(b, bit)
        }
        0x19 => b.apply(not, x),
        _ => unreachable!("unsupported unary opcode"),
    }
}

/// Three-gas binary instructions. The caller binds the opcode to the
/// authenticated instruction byte before specializing this circuit.
pub fn binary(b: &mut Builder<impl Config>, op: u8, x: Wire, y: Wire) -> Wire {
    match op {
        0x01 => wrapping_add(b, x, y),
        0x03 => wrapping_sub(b, x, y),
        0x10..=0x13 => {
            let (a, d) = if op & 1 == 0 { (x, y) } else { (y, x) };
            let (a, d) = if op & 2 != 0 {
                (signed_key(b, a), signed_key(b, d))
            } else {
                (a, d)
            };
            let (_, lt) = overflowing_sub(b, a, d);
            stack_word(b, lt)
        }
        0x14 => {
            let diff = b.apply(xor, (x, y));
            let same = is_zero(b, diff);
            stack_word(b, same)
        }
        0x16 => b.and(x, y),
        0x17 => {
            let both = b.and(x, y);
            let diff = b.apply(xor, (x, y));
            b.apply(xor, (both, diff))
        }
        0x18 => b.apply(xor, (x, y)),
        0x1a => byte(b, x, y),
        0x1b => shl(b, y, x),
        0x1c => shr(b, y, x),
        0x1d => sar(b, y, x),
        _ => unreachable!("unsupported binary opcode"),
    }
}

#[doc(hidden)]
#[advice(pure)]
pub fn significant_mask(x: U<256>) -> U<256> {
    let mut words = x.words();
    let mut seen = false;
    for word in words.iter_mut().rev() {
        if seen {
            *word = u64::MAX;
        } else if *word != 0 {
            *word = u64::MAX >> word.leading_zeros();
            seen = true;
        }
    }
    U::from_words(words)
}

/// The input is one-hot at the most significant set bit or all zero.
/// Extend to a genuinely affine map on arbitrary inputs for extraction.
#[doc(hidden)]
#[affine]
pub fn leading_count(highest: U<256>) -> (U<9>, u32) {
    // Both CLZ and the cost of EXP are affine on this one-hot encoding.
    // With no set bit they return 256 and the base fee of 10.
    let mut count = 256;
    let mut gas = 10;
    for (i, mut limb) in highest.words().into_iter().enumerate() {
        while limb != 0 {
            let bit = i * 64 + limb.trailing_zeros() as usize;
            count ^= 256 | (255 - bit);
            gas ^= 10 ^ (10 + 50 * (1 + bit as u32 / 8));
            limb &= limb - 1;
        }
    }
    (U::from_words([count as u64]), gas)
}

#[scoped]
pub fn leading_zeros_and_exp_cost(b: &mut Builder, x: Wire) -> (Wire, Wire) {
    // m[i] = x[i] OR m[i+1]. The high sentinel is zero, so this proves
    // the complete suffix mask with one packed product.
    let [mask] = significant_mask::apply(b, [x]);
    let mask = b.to_wtns(mask);
    let next = b.apply(shift_down, (mask, 1));
    let nx = b.apply(not, x);
    let nn = b.apply(not, next);
    let nm = b.apply(not, mask);
    b.assert_and(nx, nn, nm);
    let highest = b.apply(xor, (mask, next));
    b.apply(leading_count, highest)
}
