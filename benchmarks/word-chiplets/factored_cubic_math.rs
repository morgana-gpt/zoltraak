//! Actual factored source versus an independent dense polynomial.
//! General E-valued triples, nonzero claims and forced zero leaves are covered.
pub use rcs::{Error, ErrorPath, ErrorType, Result};
#[path = "../../src/word_chiplets/factored_cubic.rs"]
mod actual;
use actual::{FactoredCubic, Triple};
use primitives::{field::F128, multilinear::poly_eval};
use serde_json::json;
const ZERO: Triple = [F128::ZERO; 3];
fn v(seed: u64) -> F128 {
    F128::new(
        seed.wrapping_mul(0x9e3779b97f4a7c15),
        seed.wrapping_mul(0xd1b54a32d192ed03),
    )
}
fn weight(factors: &[[F128; 2]], index: usize) -> F128 {
    factors
        .iter()
        .enumerate()
        .fold(F128::ONE, |out, (bit, leaf)| out * leaf[(index >> bit) & 1])
}
fn reference(values: &[Triple], factors: &[[F128; 2]], scale: F128) -> [F128; 4] {
    let mut out = [F128::ZERO; 4];
    for pair in 0..values.len().div_ceil(2) {
        let a = values[2 * pair];
        let b = values.get(2 * pair + 1).copied().unwrap_or(ZERO);
        let da = a[0] + b[0];
        let db = a[1] + b[1];
        let dc = a[2] + b[2];
        let w0 = scale * weight(factors, 2 * pair);
        let w1 = scale * weight(factors, 2 * pair + 1);
        let dw = w0 + w1;
        let c0 = a[0] * a[1] + a[2];
        let c1 = a[0] * db + da * a[1] + dc;
        let c2 = da * db;
        out[0] += w0 * c0;
        out[1] += w0 * c1 + dw * c0;
        out[2] += w0 * c2 + dw * c1;
        out[3] += dw * c2;
    }
    out
}
fn bind(values: &mut Vec<Triple>, r: F128) {
    let n = values.len().div_ceil(2);
    for i in 0..n {
        let a = values[2 * i];
        let b = values.get(2 * i + 1).copied().unwrap_or(ZERO);
        values[i] = std::array::from_fn(|j| a[j] + r * (a[j] + b[j]));
    }
    values.truncate(n);
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let (mut cases, mut rounds, mut zero_leaf, mut zero_prefix) = (0, 0, 0, 0);
    for count in [
        0usize, 1, 2, 3, 7, 15, 31, 63, 64, 65, 127, 128, 129, 255, 256, 257, 511, 512, 513, 1023,
        1024, 1025,
    ] {
        let base = count.max(1).next_power_of_two().ilog2() as usize;
        for extra in if count <= 65 { vec![0, 2] } else { vec![0] } {
            let bits = base + extra;
            for mode in 0..6 {
                let mut factors: Vec<_> = (0..bits)
                    .map(|bit| [v(13 + bit as u64), v(61 + bit as u64)])
                    .collect();
                if mode == 1 {
                    for leaf in &mut factors {
                        *leaf = [F128::ONE, F128::ONE];
                    }
                }
                if mode == 2 && !factors.is_empty() {
                    factors[0][1] = F128::ZERO;
                }
                if mode == 3 && bits > 7 {
                    factors[7][1] = F128::ZERO;
                }
                if mode == 4 && !factors.is_empty() {
                    factors[bits - 1] = [F128::ZERO, F128::ZERO];
                }
                let mut values: Vec<Triple> = (0..count)
                    .map(|i| std::array::from_fn(|j| v(1001 + 3 * i as u64 + j as u64)))
                    .collect();
                let claim = values
                    .iter()
                    .enumerate()
                    .map(|(i, a)| weight(&factors, i) * (a[0] * a[1] + a[2]))
                    .sum();
                let mut state = FactoredCubic::new(values.clone(), factors.clone(), claim)?;
                let mut scale = F128::ONE;
                for axis in 0..bits {
                    let expected = reference(&values, &factors, scale);
                    let message = state.message()?;
                    assert_eq!(
                        message, expected,
                        "polynomial count={count}, extra={extra}, mode={mode}, axis={axis}"
                    );
                    assert_eq!(message[1] + message[2] + message[3], state.claim());
                    if factors[0][1] == F128::ZERO {
                        zero_leaf += 1;
                    }
                    let mut r = v(10003 + axis as u64);
                    if mode == 5 && axis == 0 {
                        let slope = factors[0][0] + factors[0][1];
                        if slope != F128::ZERO {
                            r = factors[0][0] * slope.inv();
                            zero_prefix += 1;
                        }
                    }
                    state.bind(r, message)?;
                    bind(&mut values, r);
                    let leaf = factors.remove(0);
                    scale *= leaf[0] + r * (leaf[0] + leaf[1]);
                    assert_eq!(state.claim(), poly_eval(&expected, r));
                    rounds += 1;
                }
                let [a, b, c] = values.first().copied().unwrap_or(ZERO);
                assert_eq!(state.terminal()?, [scale, a, b, c]);
                assert!(state.message().is_err());
                assert!(state.bind(F128::ONE, [F128::ZERO; 4]).is_err());
                cases += 1;
            }
        }
    }
    assert!(FactoredCubic::new(vec![ZERO; 3], vec![[F128::ONE; 2]], F128::ZERO).is_err());
    assert!(FactoredCubic::new(vec![], vec![[F128::ONE; 2]; 25], F128::ZERO).is_err());
    println!(
        "{}",
        json!({"scope":"independent dense full-polynomial equality against actual factored source; no PCS/performance claim", "cases":cases, "round_polynomials":rounds, "forced_zero_leaf_rounds":zero_leaf, "forced_zero_prefix_cases":zero_prefix, "dimension_rejections":2})
    );
    Ok(())
}
