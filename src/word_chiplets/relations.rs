//! Native semantics of the proposed fixed word chiplets.
//!
//! These predicates are relation oracles, not polynomial encodings, proving
//! algorithms or verifier checks. A chiplet proof must reduce its relation to
//! openings of the committed K-word inputs and outputs. In particular, integer
//! multiplication below is not multiplication in K.

/// Native semantics of the single Add64 primitive.
///
/// Ports are `[a, b, sum, outgoing, initial_residual]`. Only bit 0 of outgoing
/// and residual is constrained; a full-word Boolean range, if required by the
/// source, is a separate obligation. The compiler supplies the first limb's
/// residual as `a ^ b ^ sum ^ expected_cin` and an interior limb's residual as
/// zero. The predecessor links an interior limb through its derived carry word.
pub fn uniform_add64_holds([a, b, sum, outgoing, initial_residual]: [u64; 5]) -> bool {
    let carries = a ^ b ^ sum;
    let majority = ((a ^ carries) & (b ^ carries)) ^ carries;
    initial_residual & 1 == 0 && majority == ((carries >> 1) | ((outgoing & 1) << 63))
}

/// Historical four-form metadata, retained for baseline-only consumers.
/// Runtime Add64 now uses the single relation `uniform_add64_holds`.
///
/// Raw ports are `[a, b, sum, initial_if_bound, outgoing_if_bound]`. Only bit 0
/// of either carry word is used; a full-word Boolean range is a separate source
/// obligation when that is required. An interior limb may leave its initial
/// carry unbound because its predecessor binds the same `a ^ b ^ sum` view.
/// An unbound outgoing carry is discarded, giving a modular final limb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddBoundary {
    pub bind_initial: bool,
    pub bind_outgoing: bool,
}

impl AddBoundary {
    pub const fn ports(self) -> usize {
        3 + self.bind_initial as usize + self.bind_outgoing as usize
    }

    pub const fn initial_port(self) -> Option<usize> {
        if self.bind_initial { Some(3) } else { None }
    }

    pub const fn outgoing_port(self) -> Option<usize> {
        if self.bind_outgoing {
            Some(3 + self.bind_initial as usize)
        } else {
            None
        }
    }
}

/// Native relation of the four-form Add64 chiplet, without a carry-vector word.
///
/// The low 63 majority bits link adjacent derived incoming carries. A bound
/// initial or outgoing boundary checks only the corresponding carry word's
/// low bit. Upper bits of a carry word have no effect on this relation.
pub fn add64_boundary_holds(ports: &[u64], boundary: AddBoundary) -> bool {
    if ports.len() != boundary.ports() {
        return false;
    }
    let (a, b, sum) = (ports[0], ports[1], ports[2]);
    let carries = a ^ b ^ sum;
    let outgoing = ((a ^ carries) & (b ^ carries)) ^ carries;
    if (outgoing & (u64::MAX >> 1)) != carries >> 1 {
        return false;
    }
    if let Some(initial) = boundary.initial_port() {
        if (carries ^ ports[initial]) & 1 != 0 {
            return false;
        }
    }
    if let Some(next) = boundary.outgoing_port() {
        if (outgoing >> 63) != (ports[next] & 1) {
            return false;
        }
    }
    true
}

/// Historical native relation metadata, retained for baseline-only consumers.
/// Runtime Add64 uses the four forms in `AddBoundary` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddExit {
    /// `next_carry_word` is the K-linear view `a_next ^ b_next ^ sum_next`.
    Continue,
    /// The final carry is discarded, as in addition modulo 2^(64 * limbs).
    Modular,
    /// `next_carry_word` is the actual Boolean result to which carry is bound.
    BindBoolean,
}

/// Public chain-boundary metadata, never a witness-selected carry policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Add64Layout {
    /// Present only on the first limb. ADD starts with false; SUB, expressed
    /// as `a + ~b + 1`, starts with true.
    pub initial_carry: Option<bool>,
    pub exit: AddExit,
}

/// Check a limb addition without an independently supplied carry vector.
///
/// Let `k = a ^ b ^ sum`. Its bits are all incoming carries. The majority
/// word `g` below contains the outgoing carries. Low positions of `g` must
/// equal the succeeding positions of `k`; its top position is linked to the
/// next limb or to the requested Boolean carry output.
pub fn add64_holds(a: u64, b: u64, sum: u64, next_carry_word: u64, layout: Add64Layout) -> bool {
    let carries = a ^ b ^ sum;
    // Majority(a,b,k) = ((a XOR k) AND (b XOR k)) XOR k.
    // The equivalent Boolean quadratic needs one AND per bit, not two.
    let outgoing = ((a ^ carries) & (b ^ carries)) ^ carries;
    if (outgoing & (u64::MAX >> 1)) != carries >> 1 {
        return false;
    }
    if let Some(initial) = layout.initial_carry {
        if carries & 1 != u64::from(initial) {
            return false;
        }
    }
    match layout.exit {
        AddExit::Continue => outgoing >> 63 == next_carry_word & 1,
        AddExit::Modular => true,
        AddExit::BindBoolean => next_carry_word <= 1 && outgoing >> 63 == next_carry_word,
    }
}

/// Native whole-chain semantics, including the public links between limbs.
/// Limbs are ordered from least significant to most significant. No carries
/// are supplied as witness data: every interior link is a view of the next
/// three committed words.
pub fn add_chain_holds(
    a: &[u64],
    b: &[u64],
    sum: &[u64],
    initial_carry: bool,
    final_carry: Option<bool>,
) -> bool {
    if a.is_empty() || a.len() != b.len() || a.len() != sum.len() {
        return false;
    }
    (0..a.len()).all(|i| {
        let (next, exit) = if i + 1 < a.len() {
            (a[i + 1] ^ b[i + 1] ^ sum[i + 1], AddExit::Continue)
        } else if let Some(carry) = final_carry {
            (u64::from(carry), AddExit::BindBoolean)
        } else {
            (0, AddExit::Modular)
        };
        add64_holds(
            a[i],
            b[i],
            sum[i],
            next,
            Add64Layout {
                initial_carry: (i == 0).then_some(initial_carry),
                exit,
            },
        )
    })
}

/// Bitwise conjunction, containing 64 independent Boolean products.
pub fn and64_holds(a: u64, b: u64, product: u64) -> bool {
    a & b == product
}

/// Quadratic multiplication in the binary base field, not integer arithmetic.
pub fn field_mul64_holds(a: u64, b: u64, product: u64) -> bool {
    (crate::K(a) * crate::K(b)).0 == product
}

fn mask(bits: u32) -> Option<u64> {
    match bits {
        0 => Some(0),
        1..=63 => Some((1u64 << bits) - 1),
        64 => Some(u64::MAX),
        _ => None,
    }
}

/// A type-width obligation. Every u64 is a K element, but only the specified
/// initial binary coordinates may be nonzero in a narrow integer value.
pub fn range64_holds(value: u64, bits: u32) -> bool {
    mask(bits).is_some_and(|mask| value & !mask == 0)
}

/// Exact integer multiplication of two at-most-32-bit values. Public width
/// parameters allow, for example, the EVM memory formula's 21-by-22-bit case.
/// The product is a committed result word; a future proof must enforce the
/// integer relation and both range obligations inside the chiplet.
pub fn narrow_mul32_holds(a: u64, b: u64, product: u64, a_bits: u32, b_bits: u32) -> bool {
    a_bits <= 32
        && b_bits <= 32
        && range64_holds(a, a_bits)
        && range64_holds(b, b_bits)
        && u128::from(a) * u128::from(b) == u128::from(product)
}

/// One exact split. Equivalently it checks a concatenation in reverse.
/// Unlike an arbitrary shift, its reconstruction is K-linear once both
/// width obligations are enforced, because K's bit basis is polynomial.
pub fn split64_holds(word: u64, low: u64, high: u64, low_bits: u32) -> bool {
    let Some(low_mask) = mask(low_bits) else {
        return false;
    };
    let expected_high = if low_bits == 64 { 0 } else { word >> low_bits };
    low == word & low_mask && high == expected_high
}

/// A checked fixed slice. Its public geometry never wraps around the word.
pub fn slice64_holds(word: u64, result: u64, offset: u32, bits: u32) -> bool {
    if offset > 64 || bits > 64 - offset {
        return false;
    }
    if bits == 0 {
        return result == 0;
    }
    result == (word >> offset) & mask(bits).unwrap()
}

/// A right funnel shift joining two neighboring words. This is sufficient
/// for unaligned copies and cross-limb word shifts after selecting neighbors.
/// Selection of those neighbors is a separate, checked operation.
pub fn funnel_right64_holds(low: u64, high: u64, amount: u64, result: u64) -> bool {
    if amount >= 64 {
        return false;
    }
    let expected = if amount == 0 {
        low
    } else {
        (low >> amount) | (high << (64 - amount))
    };
    result == expected
}

/// Sign-extend the low `bits` binary coordinates. The empty value is zero.
/// The width itself is checked rather than masked modulo 64.
pub fn sign_extend64_holds(word: u64, bits: u64, result: u64) -> bool {
    if bits > 64 {
        return false;
    }
    if bits == 0 {
        return result == 0;
    }
    let low_mask = mask(bits as u32).unwrap();
    let low = word & low_mask;
    let expected = if word >> (bits - 1) & 1 == 0 {
        low
    } else {
        low | !low_mask
    };
    result == expected
}
