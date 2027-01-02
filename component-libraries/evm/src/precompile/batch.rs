//! Fixed-size precompile tuples and Osaka multi-scalar pricing.
use super::*;

use rcs::dsl::build::{
    Dag, affine,
    helpers::{assert_equal, checked_narrow, is_zero},
};

#[doc(hidden)]
#[advice(pure)]
pub fn divide_length(bytes: U<26>, stride: U<9>) -> (U<20>, U<9>) {
    let (n, k) = (bytes.words()[0], stride.words()[0]);
    (U::from_words([n / k]), U::from_words([n % k]))
}

/// Return the number of complete tuples or reject the entire buffer.
/// Check the quotient even on malformed lengths. BN254 accepts zero pairs.
pub(super) fn count(
    b: &mut Builder<impl Config>,
    bytes: Wire,
    stride: u64,
    allow_empty: bool,
) -> Option<Wire> {
    assert!((160..=384).contains(&stride));
    let len = checked_narrow(b, bytes, 26);
    let stride = b.constant(9, &[stride]);
    let [q, r] = divide_length::apply(b, [len, stride]);
    let n = b.to_wtns(q);
    let tail = b.to_wtns(r);
    assert_lt(b, tail, stride);
    let size = b.apply(zero_ext_high, (stride, 20));
    let prefix = mul(b, n, size);
    let extra = b.apply(zero_ext_high, (tail, 40));
    let total = checked_add(b, prefix, extra);
    let len = b.apply(zero_ext_high, (len, 40));
    assert_equal(b, total, len);
    let mut valid = is_zero(b, tail);
    if !allow_empty {
        let empty = is_zero(b, n);
        let nonzero = b.apply(not, empty);
        valid = b.and(valid, nonzero);
    }
    b.branch(valid).then_some(n)
}

// EIP-2537, one entry for each k in 1..=128. All larger batches use
// entry 128. Indexing with a constrained one-hot vector keeps the lookup
// affine and independent of the supplied point coordinates.
const G1: [u16; 128] = [
    1000, 949, 848, 797, 764, 750, 738, 728, 719, 712, 705, 698, 692, 687, 682, 677, 673, 669, 665,
    661, 658, 654, 651, 648, 645, 642, 640, 637, 635, 632, 630, 627, 625, 623, 621, 619, 617, 615,
    613, 611, 609, 608, 606, 604, 603, 601, 599, 598, 596, 595, 593, 592, 591, 589, 588, 586, 585,
    584, 582, 581, 580, 579, 577, 576, 575, 574, 573, 572, 570, 569, 568, 567, 566, 565, 564, 563,
    562, 561, 560, 559, 558, 557, 556, 555, 554, 553, 552, 551, 550, 549, 548, 547, 547, 546, 545,
    544, 543, 542, 541, 540, 540, 539, 538, 537, 536, 536, 535, 534, 533, 532, 532, 531, 530, 529,
    528, 528, 527, 526, 525, 525, 524, 523, 522, 522, 521, 520, 520, 519,
];
const G2: [u16; 128] = [
    1000, 1000, 923, 884, 855, 832, 812, 796, 782, 770, 759, 749, 740, 732, 724, 717, 711, 704,
    699, 693, 688, 683, 679, 674, 670, 666, 663, 659, 655, 652, 649, 646, 643, 640, 637, 634, 632,
    629, 627, 624, 622, 620, 618, 615, 613, 611, 609, 607, 606, 604, 602, 600, 598, 597, 595, 593,
    592, 590, 589, 587, 586, 584, 583, 582, 580, 579, 578, 576, 575, 574, 573, 571, 570, 569, 568,
    567, 566, 565, 563, 562, 561, 560, 559, 558, 557, 556, 555, 554, 553, 552, 552, 551, 550, 549,
    548, 547, 546, 545, 545, 544, 543, 542, 541, 541, 540, 539, 538, 537, 537, 536, 535, 535, 534,
    533, 532, 532, 531, 530, 530, 529, 528, 528, 527, 526, 526, 525, 524, 524,
];

#[doc(hidden)]
#[affine]
pub fn double_price(mask: u128) -> (u16, u16) {
    let mut mask = mask;
    let (mut first, mut second) = (0, 0);
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        first ^= G1[i] * 24;
        second ^= G2[i] * 45;
        mask &= mask - 1;
    }
    (first, second)
}

// Charge floor(k * discount * multiplication_cost / 1000). In G2 the
// division by two must come after the multiplication by k.
pub(super) fn msm_fee(b: &mut Builder<impl Config>, count: Wire, g2: bool) -> Wire {
    let one = b.constant(20, &[1]);
    let index = checked_sub(b, count.expect_width(20), one);
    let (lo, hi) = b.apply(split, (index, 7));
    let fits = is_zero(b, hi);
    let last = b.constant(7, &[127]);
    let i = select(b, fits, lo, last);
    let bit = b.constant(128, &[1, 0]);
    let mask = shl(b, bit, i);
    let (a, d) = b.apply(double_price, mask);
    let price = b.apply(zero_ext_high, (if g2 { d } else { a }, 20));
    let full = mul(b, count, price);
    let gas = b.apply(split, (full, 1)).1;
    // The 26-bit byte limit and the two maximum discounts bound the
    // charge below 2^32 even when the input consumes the full extent.
    checked_narrow(b, gas, 32)
}
