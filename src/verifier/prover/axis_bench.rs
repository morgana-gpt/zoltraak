//! Feature-gated, isolated kernel experiment. This does not introduce a proof profile.
use super::{
    cubic::{BooleanRow, Cubic, Row, Weight},
    *,
};
use crate::description::{AffineBit, Layer};
use donor::{__generic as basis, kernels, rmfe::RMFE};
use serde_json::{Value, json};
use std::time::Instant;
const Z: F128 = F128::ZERO;
const O: F128 = F128::ONE;
type Bits = Vec<Vec<u64>>;
type AbcBits = [Bits; 3];
type Encoded = Vec<Vec<[u32; 3]>>;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn point(n: usize, tag: u64) -> Vec<F128> {
    (0..n)
        .map(|i| {
            let a = (i as u64 + tag).wrapping_mul(0x9e3779b97f4a7c15);
            F128::new(a, a.rotate_left(23) ^ 0xd1b54a32d192ed03)
        })
        .collect()
}
fn log(n: usize) -> usize {
    n.max(1).next_power_of_two().trailing_zeros() as usize
}
fn eval(p: &[F128], r: F128) -> F128 {
    p.iter().rev().fold(Z, |v, &c| v * r + c)
}
fn bit(v: u64) -> F128 {
    if v == 0 { Z } else { O }
}
fn dot(a: &[F128], b: &[F128]) -> F128 {
    super::poly::dot(a, b)
}
/// Transpose physical 64-bit lanes, masking both ragged dimensions.
fn transpose(cols: &Bits, n: usize) -> Bits {
    let blocks = parallel::map_collect(n.div_ceil(64), |block| {
        let live = (n - 64 * block).min(64);
        let mut out = vec![vec![0; cols.len().div_ceil(64)]; live];
        for (g, rows) in cols.chunks(64).enumerate() {
            let mut tile = [0u64; 64];
            for (dst, row) in tile.iter_mut().zip(rows) {
                *dst = row[block];
            }
            basis::transpose64(&mut tile);
            for (i, row) in out.iter_mut().enumerate() {
                row[g] = tile[i];
            }
        }
        out
    });
    blocks.into_iter().flatten().collect()
}
fn maps(layer: &Layer) -> [&[AffineBit]; 3] {
    [&layer.left, &layer.right, &layer.add]
}
fn linear_bits(layer: &Layer, input: &Bits, n: usize) -> AbcBits {
    maps(layer).map(|forms| {
        parallel::map_collect(forms.len(), |j| {
            let f = &forms[j];
            let mut out = vec![if f.constant { u64::MAX } else { 0 }; n.div_ceil(64)];
            for &term in &f.terms {
                for (dst, &v) in out.iter_mut().zip(&input[term as usize]) {
                    *dst ^= v;
                }
            }
            if n % 64 != 0 {
                *out.last_mut().unwrap() &= (1 << (n % 64)) - 1;
            }
            out
        })
    })
}
fn embed_column(bits: &[u64], n: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(n.div_ceil(16));
    for block in 0..n.div_ceil(512) {
        let mut v = [0u64; 8];
        let start = 8 * block;
        let count = (bits.len() - start).min(8);
        v[..count].copy_from_slice(&bits[start..start + count]);
        out.extend(
            kernels::embed(&v)
                .into_iter()
                .take((n.div_ceil(16) - 32 * block).min(32)),
        );
    }
    out
}
fn linear_encoded(layer: &Layer, input: &Bits, n: usize) -> (Vec<Vec<[u32; 3]>>, f64, f64) {
    let t = Instant::now();
    let encoded = parallel::map_collect(input.len(), |i| embed_column(&input[i], n));
    let encoding = ms(t);
    let t = Instant::now();
    let forms = maps(layer);
    let columns = parallel::map_collect(layer.left.len(), |row| {
        (0..n.div_ceil(16))
            .map(|g| {
                std::array::from_fn(|j| {
                    let f = &forms[j][row];
                    let live = (n - 16 * g).min(16);
                    let mut v = if f.constant {
                        RMFE.embed(if live == 16 {
                            u16::MAX
                        } else {
                            (1u16 << live) - 1
                        })
                    } else {
                        0
                    };
                    for &term in &f.terms {
                        v ^= encoded[term as usize][g];
                    }
                    v
                })
            })
            .collect::<Vec<_>>()
    });
    let mapping = ms(t);
    (columns, encoding, mapping)
}
fn encoded_abc(abc: &AbcBits, n: usize, axis: &str) -> Encoded {
    let transposed = if axis == "x" {
        Some(abc.each_ref().map(|v| transpose(v, n)))
    } else {
        None
    };
    let cols = transposed.as_ref().unwrap_or(abc);
    let inner = if axis == "x" { abc[0].len() } else { n };
    let embedded = parallel::map_collect(cols[0].len(), |i| {
        let e = std::array::from_fn::<_, 3, _>(|j| embed_column(&cols[j][i], inner));
        (0..inner.div_ceil(16))
            .map(|g| [e[0][g], e[1][g], e[2][g]])
            .collect::<Vec<_>>()
    });
    // Output order: outer = instance pack (y) or instance (x), inner = row/row pack.
    if axis == "x" {
        embedded
    } else {
        parallel::map_collect(n.div_ceil(16), |g| {
            embedded.iter().map(|row| row[g]).collect()
        })
    }
}
fn products(encoded: &Encoded, inner_w: &[F128], outer_w: &[F128]) -> Vec<F128> {
    let jobs: Vec<_> = encoded
        .iter()
        .enumerate()
        .flat_map(|(row, v)| (0..v.len().div_ceil(32)).map(move |g| (row, g)))
        .collect();
    parallel::map_reduce(
        jobs.len(),
        || vec![Z; 47],
        |job| {
            let (row, g) = jobs[job];
            let v = &encoded[row][32 * g..];
            let n = v.len().min(32);
            let e: [[u32; 32]; 3] =
                std::array::from_fn(|j| std::array::from_fn(|i| v.get(i).map_or(0, |v| v[j])));
            let mut bits = [0u64; 64];
            bits[..32].copy_from_slice(&crate::kernels::packed::products(&e[0], &e[1], &e[2]));
            basis::transpose64(&mut bits);
            (0..47)
                .map(|j| {
                    let mut mask = bits[j] as u32;
                    let mut sum = Z;
                    while mask != 0 {
                        let i = mask.trailing_zeros() as usize;
                        if i < n {
                            sum += inner_w[32 * g + i];
                        }
                        mask &= mask - 1;
                    }
                    outer_w[row] * sum
                })
                .collect::<Vec<_>>()
        },
        |mut a, b| {
            for (x, y) in a.iter_mut().zip(b) {
                *x += y;
            }
            a
        },
    )
}
fn projection(coeff: &[F128], mu: &[F128; 16]) -> F128 {
    let weights = crate::verifier::rmfe::projection_weights(&mu.map(scalar));
    dot(coeff, &weights.into_iter().map(native).collect::<Vec<_>>())
}
fn part(abc: &AbcBits, n: usize) -> Part {
    let mut channels: [Vec<tables::Values>; 6] = std::array::from_fn(|_| vec![]);
    for j in 0..3 {
        channels[j + 3] = abc[j].iter().cloned().map(tables::Values::Bits).collect();
    }
    Part {
        n,
        input: vec![],
        channels,
        word_input: None, component_packs: None,
    }
}
fn original_x(abc: &AbcBits, row_high: &[F128], y: &[F128], scales: &[F128; 3]) -> Vec<F128> {
    let yy = eq_table(y);
    let rr = eq_table(row_high);
    // A 64-instance weight table reused across all row blocks; the fold kernel
    // returns 64 row projections, avoiding one field operation per input bit.
    let folds: Vec<_> = yy
        .chunks(64)
        .map(|w| {
            let mut v = w.to_vec();
            v.resize(64, Z);
            crate::kernels::packed::BitColumnWeights::new(&v)
        })
        .collect();
    parallel::map_reduce(
        abc[0].len().div_ceil(64),
        || [Z; 16],
        |tile| {
            let mut out = [Z; 16];
            for (j, operand) in abc.iter().enumerate() {
                let mut sums = [Z; 64];
                for (g, fold) in folds.iter().enumerate() {
                    let mut v = [0u64; 64];
                    // transpose turns 64 row bitplanes into instance-indexed words.
                    for (dst, col) in v.iter_mut().zip(operand.iter().skip(64 * tile).take(64)) {
                        *dst = col.get(g).copied().unwrap_or(0);
                    }
                    basis::transpose64(&mut v);
                    let folded = fold.fold(&v);
                    for (sum, v) in sums.iter_mut().zip(folded) {
                        *sum += v;
                    }
                }
                for (r, v) in sums.into_iter().enumerate() {
                    let high = (64 * tile + r) / 16;
                    if let Some(&w) = rr.get(high) {
                        out[r % 16] += w * scales[j] * v;
                    }
                }
            }
            out
        },
        |a, b| std::array::from_fn(|i| a[i] + b[i]),
    )
    .to_vec()
}
fn normalize(
    mut values: Vec<F128>,
    mu: &[F128],
    initial: F128,
    challenges: &[F128],
) -> (F128, F128) {
    let mut weights = mu.to_vec();
    let mut claim = initial;
    assert_eq!(
        dot(&values, &weights),
        claim,
        "embedding terminal does not match original ABC"
    );
    for &r in challenges {
        let mut p = crate::kernels::sumcheck::product_round(&values, &weights);
        // The production kernel omits the linear coefficient: it is inferred
        // from the incoming claim, exactly as add_round_poly does.
        p[1] = claim + p[2];
        assert_eq!(p[1] + p[2], claim, "normalization round boundary");
        claim = eval(&p, r);
        poly::fold(&mut values, r);
        poly::fold(&mut weights, r);
        assert_eq!(claim, dot(&values, &weights), "normalization bind");
    }
    assert_eq!(claim, values[0] * weights[0]);
    (values[0], weights[0])
}
fn terminal_original(abc: &AbcBits, a: &[F128], y: &[F128], scales: &[F128; 3]) -> F128 {
    // Independent direct Boolean multilinear oracle, used only for small fixtures.
    let aa = eq_table(a);
    let yy = eq_table(y);
    let mut total = Z;
    for j in 0..3 {
        let mut operand = Z;
        for (row, col) in abc[j].iter().enumerate() {
            let mut v = Z;
            for (g, &word) in col.iter().enumerate() {
                let mut mask = word;
                while mask != 0 {
                    let k = mask.trailing_zeros() as usize;
                    v += yy[64 * g + k];
                    mask &= mask - 1;
                }
            }
            operand += aa[row] * v;
        }
        total += scales[j] * operand;
    }
    total
}
/// Same inputs for each orientation, deterministic challenge fixture, checked
/// polynomial boundaries. No commitment, Fiat–Shamir or verifier acceptance claim.
pub fn run(layer: &Layer, frames: &[Vec<u64>], mode: &str, check: bool) -> Value {
    assert!(matches!(
        mode,
        "ordinary" | "ordinary-current" | "x" | "y" | "y-w" | "rmfe16" | "rs64"
    ));
    assert!(!frames.is_empty());
    let rows = layer.left.len();
    let n = frames.len();
    assert!(rows > 0 && layer.right.len() == rows && layer.add.len() == rows);
    let ab = log(rows).max(4);
    let yb = log(n).max(if mode == "rs64" { 6 } else { 4 });
    let canonical_y = point(log(n).max(6), 440);
    let yh = yb - 4;
    let beta_a = point(ab, 110);
    let beta_y = point(yb, 220);
    let random_a = point(ab, 330);
    let random_y = point(yb, 440);
    let xi = point(1, 550)[0];
    let scales: [F128; 3] = point(3, 660).try_into().unwrap();
    let mut timing = serde_json::Map::new();
    let start = Instant::now();
    let t = Instant::now();
    let input_words = frames.iter().map(Vec::len).max().unwrap();
    let words: Bits = (0..input_words)
        .map(|w| {
            frames
                .iter()
                .map(|f| f.get(w).copied().unwrap_or(0))
                .collect()
        })
        .collect();
    // transpose expects packed words of SOURCE bits, so first turn frames into columns.
    let input = parallel::map_collect(input_words, |w| {
        let mut planes = vec![vec![0u64; n.div_ceil(64)]; 64];
        for g in 0..n.div_ceil(64) {
            let mut tile = [0u64; 64];
            let live = (n - 64 * g).min(64);
            tile[..live].copy_from_slice(&words[w][64 * g..64 * g + live]);
            basis::transpose64(&mut tile);
            for b in 0..64 {
                planes[b][g] = tile[b];
            }
        }
        planes
    })
    .into_iter()
    .flatten()
    .collect::<Bits>();
    drop(words);
    timing.insert("scatter_ms".into(), json!(ms(t)));
    let t = Instant::now();
    let abc = linear_bits(layer, &input, n);
    let linear_ms = ms(t);
    timing.insert("bit_linear_maps_ms".into(), json!(linear_ms));
    // Every row is checked independently, including malformed benchmark witnesses.
    if check {
        for r in 0..rows {
            for g in 0..n.div_ceil(64) {
                assert_eq!(abc[0][r][g] & abc[1][r][g] ^ abc[2][r][g], 0);
            }
        }
    }
    let axis_low = if mode == "x" {
        &beta_a[..4]
    } else {
        &beta_y[..4]
    };
    let low_weights: [F128; 16] = eq_table(axis_low).try_into().unwrap();
    let mut encode_w = None;
    let mut prepared_y = None;
    let is_y = matches!(mode, "y" | "y-w");
    if mode == "y-w" {
        let front_start = Instant::now();
        let (encoded, encoding_ms, mapping_ms) = linear_encoded(layer, &input, n);
        let front_maps_ms = ms(front_start);
        // A directly measured encode-w-first path; original bit ABC is retained
        // for this prototype's normalization, and its map cost is charged.
        // Compare the alternative with independently computed bit maps before the
        // reduction timer, then release it. Keep full checks for small fixtures.
        let sample_rows = if check { rows.min(128) } else { 4 };
        for r in 0..sample_rows {
            for g in [0, n.div_ceil(16) - 1] {
                let expected = std::array::from_fn::<_, 3, _>(|j| {
                    let word = abc[j][r][g / 4];
                    RMFE.embed((word >> (16 * (g % 4))) as u16)
                });
                assert_eq!(encoded[r][g], expected);
            }
        }
        let layout_start = Instant::now();
        let row_first = parallel::map_collect(n.div_ceil(16), |g| {
            encoded.iter().map(|row| row[g]).collect::<Vec<_>>()
        });
        prepared_y = Some(row_first);
        drop(encoded);
        let layout_ms = ms(layout_start);
        encode_w = Some((
            encoding_ms,
            mapping_ms,
            layout_ms,
            front_maps_ms + layout_ms,
        ));
    }
    // The benchmark input is already evaluated ABC; adapting it to the
    // production-owned Part container is harness work, outside kernel timers.
    let parts = if matches!(mode, "y" | "y-w" | "ordinary-current" | "rmfe16" | "rs64") {
        vec![part(&abc, n)]
    } else {
        vec![]
    };
    let core_start = Instant::now();
    let t = Instant::now();
    let mut terminal_kappa = O;
    let mut coeff = None;
    let mut mu = None;
    let (widths, weights, mut cube) = if mode == "ordinary-current" {
        let widths = [yb, 0, ab, 0];
        let axes = [eq_table(&beta_y), vec![O], eq_table(&beta_a), vec![O]];
        let cube = super::layer::ordinary_boolean(
            &parts,
            widths,
            vec![Weight {
                scale: O,
                axes: axes.clone(),
            }],
        );
        (widths, axes, cube)
    } else if mode == "ordinary" {
        let transposed = abc.each_ref().map(|v| transpose(v, n));
        let widths = [ab, 0, yh, 4];
        let weight = Weight {
            scale: O,
            axes: [
                eq_table(&beta_a),
                vec![O],
                eq_table(&beta_y[4..]),
                eq_table(&beta_y[..4]),
            ],
        };
        let dense_bytes = rows as u128 * n as u128 * 48;
        let packed = ab >= 3
            && dense_bytes >= 64 << 20
            && dense_bytes.saturating_sub(
                dense_bytes.div_ceil(8) + 3 * rows as u128 * n.div_ceil(64) as u128 * 8,
            ) >= 32 << 20;
        timing.insert("ordinary_delayed_materialization".into(), json!(packed));
        let cube = if packed {
            let r = (0..n)
                .map(|i| BooleanRow {
                    index: ((i % 16) << yh) | (i / 16),
                    length: rows,
                    bits: std::array::from_fn(|j| transposed[j][i].clone()),
                })
                .collect();
            Cubic::from_boolean_rows(widths, r, vec![weight])
        } else {
            let r = parallel::map_collect(n, |i| Row {
                index: ((i % 16) << yh) | (i / 16),
                values: (0..rows)
                    .map(|r| std::array::from_fn(|j| bit(transposed[j][i][r / 64] >> (r % 64) & 1)))
                    .collect(),
            });
            Cubic::new(widths, r, vec![weight], O)
        };
        (
            widths,
            [
                eq_table(&beta_a),
                vec![O],
                eq_table(&beta_y[4..]),
                eq_table(&beta_y[..4]),
            ],
            cube,
        )
    } else if mode == "rmfe16" {
        // Production packing and visit-first order; absent rows remain at
        // their original coordinates, just as layer::embedded does.
        let active: Vec<usize> = (0..rows)
            .filter(|&r| abc.iter().any(|op| op[r].iter().any(|&v| v != 0)))
            .collect();
        let encoded: Encoded = parallel::map_collect(active.len(), |i| {
            let r = active[i];
            let e = std::array::from_fn::<_, 3, _>(|j| embed_column(&abc[j][r], n));
            (0..n.div_ceil(16))
                .map(|g| [e[0][g], e[1][g], e[2][g]])
                .collect()
        });
        timing.insert("abc_encoding_ms".into(), json!(ms(t)));
        let axes = [eq_table(&beta_y[4..]), vec![O], eq_table(&beta_a), vec![O]];
        let outer: Vec<F128> = active.iter().map(|&r| axes[2][r]).collect();
        let t = Instant::now();
        let product = products(&encoded, &axes[0], &outer);
        timing.insert("product_projection_ms".into(), json!(ms(t)));
        assert_eq!(projection(&product, &low_weights), Z);
        coeff = Some(eval(&product, xi));
        let mixing = basis::mu_at(xi);
        terminal_kappa = mixing.iter().sum();
        mu = Some(mixing.to_vec());
        let t = Instant::now();
        let evaluate = basis::PolyEval::new(xi, 3);
        let table = parallel::map_collect(encoded.len(), |i| Row {
            index: active[i],
            values: encoded[i]
                .iter()
                .map(|v| v.map(|p| evaluate.eval(&[u64::from(p)])))
                .collect(),
        });
        drop(encoded);
        let widths = [yb - 4, 0, ab, 0];
        let cube = Cubic::new(
            widths,
            table,
            vec![Weight {
                scale: O,
                axes: axes.clone(),
            }],
            terminal_kappa,
        );
        timing.insert("field_table_ms".into(), json!(ms(t)));
        (widths, axes, cube)
    } else if mode == "rs64" {
        use super::rs64;
        let operands: Vec<rs64::Operands> = (0..rows)
            .filter_map(|r| {
                let words = std::array::from_fn::<_, 3, _>(|j| abc[j][r].as_slice());
                words
                    .iter()
                    .any(|v| v.iter().any(|&w| w != 0))
                    .then_some(rs64::Operands {
                        component: 0,
                        row: r,
                        words,
                    })
            })
            .collect();
        let (packs, rest) = rs64::pack_weights(&beta_y[6..]);
        let row_weights = eq_table(&beta_a);
        timing.insert("rs64_setup_ms".into(), json!(ms(t)));
        let t = Instant::now();
        let message = rs64::message(&operands, &rest, |r| row_weights[r.row]);
        timing.insert("rs64_message_ms".into(), json!(ms(t)));
        let t = Instant::now();
        coeff = Some(native(crate::verifier::rs64::evaluate(
            &scalars(&message),
            scalar(xi),
        )));
        let mixing: Vec<F128> = crate::verifier::rs64::weights(scalar(xi))
            .into_iter()
            .map(native)
            .collect();
        timing.insert("rs64_interpolation_ms".into(), json!(ms(t)));
        let t = Instant::now();
        let folded = rs64::fold(&operands, &mixing);
        let table = operands
            .iter()
            .zip(folded)
            .map(|(r, values)| Row {
                index: r.row,
                values,
            })
            .collect();
        let widths = [yb - 6, 0, ab, 0];
        let axes = [packs, vec![O], row_weights, vec![O]];
        let cube = Cubic::new(
            widths,
            table,
            vec![Weight {
                scale: O,
                axes: axes.clone(),
            }],
            O,
        );
        mu = Some(mixing);
        timing.insert("rs64_field_fold_ms".into(), json!(ms(t)));
        (widths, axes, cube)
    } else {
        let encoded = if let Some(encoded) = prepared_y.take() {
            encoded
        } else {
            encoded_abc(&abc, n, mode)
        };
        timing.insert("abc_encoding_ms".into(), json!(ms(t)));
        let widths = if mode == "x" {
            [ab - 4, 0, yh, 4]
        } else {
            [ab, 0, yh, 0]
        };
        let axes = if mode == "x" {
            [
                eq_table(&beta_a[4..]),
                vec![O],
                eq_table(&beta_y[4..]),
                eq_table(&beta_y[..4]),
            ]
        } else {
            [eq_table(&beta_a), vec![O], eq_table(&beta_y[4..]), vec![O]]
        };
        let outer = if mode == "x" {
            eq_table(&beta_y)
        } else {
            eq_table(&beta_y[4..])
        };
        let t = Instant::now();
        let p = products(&encoded, &axes[0], &outer);
        timing.insert("product_projection_ms".into(), json!(ms(t)));
        assert_eq!(
            projection(&p, &low_weights),
            Z,
            "projected products must satisfy original weighted constraints"
        );
        let claim = eval(&p, xi);
        coeff = Some(claim);
        let m = basis::mu_at(xi);
        terminal_kappa = m.iter().sum();
        mu = Some(m.to_vec());
        let t = Instant::now();
        let evaluate = basis::PolyEval::new(xi, 3);
        let table = parallel::map_collect(encoded.len(), |i| Row {
            index: if mode == "x" {
                ((i % 16) << yh) | (i / 16)
            } else {
                i
            },
            values: encoded[i]
                .iter()
                .map(|v| v.map(|p| evaluate.eval(&[u64::from(p)])))
                .collect(),
        });
        let weight = Weight {
            scale: O,
            axes: axes.clone(),
        };
        let cube = Cubic::new(widths, table, vec![weight], terminal_kappa);
        drop(encoded);
        timing.insert("field_table_ms".into(), json!(ms(t)));
        (widths, axes, cube)
    };
    timing.insert("construction_ms".into(), json!(ms(t))); // for Ordinary only; RMFE uses explicit fields below
    let mut claim = coeff.unwrap_or(Z);
    let mut terminal_weight = O;
    let challenges = if mode == "rs64" {
        [random_y[6..].to_vec(), vec![], random_a.clone(), vec![]]
    } else if mode == "rmfe16" {
        [random_y[4..].to_vec(), vec![], random_a.clone(), vec![]]
    } else if mode == "ordinary-current" {
        [random_y.clone(), vec![], random_a.clone(), vec![]]
    } else {
        [
            if mode == "x" {
                random_a[4..].to_vec()
            } else {
                random_a.clone()
            },
            vec![],
            random_y[4..].to_vec(),
            if is_y { vec![] } else { random_y[..4].to_vec() },
        ]
    };
    let mut messages = 0.;
    let mut binds = 0.;
    let mut regroup = 0.;
    let mut high_y = 0.;
    let mut low_y = 0.;
    let mut rounds = 0;
    for axis in 0..4 {
        let axis_start = Instant::now();
        assert_eq!(widths[axis], challenges[axis].len());
        for &r in &challenges[axis] {
            let t = Instant::now();
            let p = cube.message();
            messages += ms(t);
            assert_eq!(p[1] + p[2] + p[3], claim, "cubic sumcheck boundary");
            claim = eval(&p, r);
            let t = Instant::now();
            cube.bind(r);
            binds += ms(t);
            rounds += 1;
        }
        let mut w = weights[axis].clone();
        for &r in &challenges[axis] {
            poly::fold(&mut w, r);
        }
        terminal_weight *= w[0];
        if axis == 2 {
            high_y += ms(axis_start);
        }
        if axis == 3 {
            low_y += ms(axis_start);
        }
        let t = Instant::now();
        cube.next();
        regroup += ms(t);
    }
    let values = cube.value();
    assert_eq!(
        claim,
        terminal_weight * (values[0] * values[1] + terminal_kappa * values[2]),
        "cubic terminal"
    );
    drop(cube);
    timing.insert("messages_ms".into(), json!(messages));
    timing.insert("binds_ms".into(), json!(binds));
    timing.insert("regroup_ms".into(), json!(regroup));
    let axis_two_name = if matches!(mode, "ordinary-current" | "rmfe16" | "rs64") {
        "constraint_rows_ms"
    } else {
        "shared_high_y_ms"
    };
    timing.insert(axis_two_name.into(), json!(high_y));
    timing.insert("low_y_ms".into(), json!(low_y));
    let t = Instant::now();
    let batch = dot(&values, &scales);
    let mut final_value = batch;
    if let Some(mu) = mu {
        let low = if mode == "rs64" {
            let aa = eq_table(&random_a);
            let rows: Vec<(F128, &[u64])> = (0..3)
                .flat_map(|j| {
                    let (aa, abc, scales) = (&aa, &abc, &scales);
                    (0..rows).map(move |r| (aa[r] * scales[j], abc[j][r].as_slice()))
                })
                .collect();
            super::rs64::normalize(&rows, &eq_table(&random_y[6..]))
        } else if is_y || mode == "rmfe16" {
            super::layer::original_low(&parts, &random_a, &[], &random_y[4..], &scales)
        } else {
            original_x(&abc, &random_a[4..], &random_y, &scales)
        };
        final_value = normalize(
            low,
            &mu,
            batch,
            if mode == "rs64" {
                &random_y[..6]
            } else if is_y || mode == "rmfe16" {
                &random_y[..4]
            } else {
                &random_a[..4]
            },
        )
        .0;
    }
    timing.insert("normalization_ms".into(), json!(ms(t)));
    let core_ms = ms(core_start);
    // Timed-stage sum excludes fixture/oracle work. The y-w variant charges
    // witness encoding, encoded maps and layout in addition to its bit cache.
    let from_abc_ms = if mode == "y-w" { None } else { Some(core_ms) };
    let from_w_ms = timing["scatter_ms"].as_f64().unwrap()
        + linear_ms
        + core_ms
        + encode_w.as_ref().map_or(0., |(_, _, _, total)| *total);
    let checked = if check {
        assert_eq!(
            final_value,
            terminal_original(&abc, &random_a, &random_y, &scales),
            "independent Boolean opening oracle"
        );
        true
    } else {
        false
    };
    // Compare original ABC openings across different minimum packing widths.
    // Padding adds zero rows, whose multilinear extension contributes 1+r.
    // This accounting is outside all kernel timers.
    let canonical_scale = canonical_y[yb..].iter().fold(O, |v, &r| v * (O + r));
    final_value *= canonical_scale;
    let _ = start;
    json!({"mode":mode,"rows":rows,"instances":n,"row_instances":rows*n,"row_bits":ab,"instance_bits":yb,"main_rounds":rounds,"normalization_rounds":if mode.starts_with("ordinary"){0}else if mode=="rs64"{6}else{4},"from_abc_ms":from_abc_ms,"from_w_ms":from_w_ms,"kernel_ms":core_ms,"encode_w_ms":encode_w.as_ref().map(|(e,_,_,_)|e),"encoded_linear_maps_ms":encode_w.as_ref().map(|(_,m,_,_)|m),"encoded_layout_ms":encode_w.as_ref().map(|(_,_,l,_)|l),"encoded_front_ms":encode_w.as_ref().map(|(_,_,_,t)|t),"phase":timing,"independent_opening_checked":checked,"terminal":[final_value.c0,final_value.c1]})
}
