//! Independent native-layout decoder and off-cube BIT-tile evaluator.
//! Does not call runtime scatter, tile mapping, transpose, or affine helpers.
use super::{fhash, Frames, Outcome};
use primitives::field::F128;
use rcs::verifier::{Header, Program, View};
use serde_json::{json, Value};
fn eq(point: &[F128]) -> Vec<F128> {
    let mut values = vec![F128::ONE];
    for &r in point {
        let n = values.len();
        values.resize(n * 2, F128::ZERO);
        for i in 0..n {
            let x = values[i];
            values[i] = x * (F128::ONE + r);
            values[n + i] = x * r;
        }
    }
    values
}
fn lut(point: &[F128]) -> Vec<[F128; 256]> {
    assert_eq!(point.len(), 6);
    let weights = eq(point);
    let mut out = vec![[F128::ZERO; 256]; 8];
    for byte in 0..8 {
        for mask in 1usize..256 {
            let bit = mask.trailing_zeros() as usize;
            out[byte][mask] = out[byte][mask & (mask - 1)] + weights[byte * 8 + bit];
        }
    }
    out
}
fn word_at_point(word: u64, table: &[[F128; 256]]) -> F128 {
    (0..8).fold(F128::ZERO, |v, b| {
        v + table[b][((word >> (8 * b)) & 255) as usize]
    })
}
fn first_visit(count: usize, b: usize) -> usize {
    count & !((1usize << (b + 1)) - 1)
}
fn bit_tile(program: &Program, t: &rcs::verifier::Tile) -> bool {
    let c = &program.components[t.component as usize];
    c.boolean_words
        .map_or(c.view == View::Bit, |n| t.local.offset < 64 * u64::from(n))
}
pub(super) fn check(
    program: &Program,
    header: &Header,
    words: &[u64],
    frames: &Frames,
    native_words: bool,
    salt: usize,
    points: bool,
) -> Outcome<Value> {
    let mut decoded: Frames = frames
        .iter()
        .map(|c| c.iter().map(|r| vec![0; r.len()]).collect())
        .collect();
    let mut seen: Vec<Vec<Vec<bool>>> = frames
        .iter()
        .map(|c| c.iter().map(|r| vec![false; r.len()]).collect())
        .collect();
    let mut decoded_words = 0usize;
    let mut padded_words = 0usize;
    let mut point_records = Vec::new();
    for (tile_id, t) in header.tiles.iter().enumerate() {
        let cid = t.component as usize;
        let b = t.instance_bits as usize;
        let n = 1usize << b;
        let y = first_visit(frames[cid].len(), b);
        let base = t.source_offset as usize;
        assert!(
            !program.components[cid].keccak,
            "fixture oracle has no checkpoint source"
        );
        let bit = bit_tile(program, t);
        let a = t.local.free_bits as usize;
        let (x0, width) = if bit {
            assert!(a >= 6);
            (t.local.offset as usize / 64, 1usize << (a - 6))
        } else {
            let prefix = program.components[cid].boolean_words.unwrap_or(0) as usize;
            (t.local.offset as usize - 63 * prefix, 1usize << a)
        };
        for j in 0..width {
            for i in 0..n {
                let got = if bit && !native_words {
                    let mut out = 0u64;
                    for k in 0..64 {
                        let source_bit = base + (j * 64 + k) * n + i;
                        out |= ((words[source_bit / 64] >> (source_bit % 64)) & 1) << k;
                    }
                    out
                } else {
                    words[base / 64 + j * n + i]
                };
                if x0 + j < frames[cid][y + i].len() {
                    assert!(!seen[cid][y + i][x0 + j], "overlapping logical source word");
                    seen[cid][y + i][x0 + j] = true;
                    assert_eq!(
                        got,
                        frames[cid][y + i][x0 + j],
                        "native source decode mismatch at component={cid},visit={},word={}",
                        y + i,
                        x0 + j
                    );
                    decoded[cid][y + i][x0 + j] = got;
                    decoded_words += 1;
                } else {
                    assert_eq!(got, 0, "nonzero native padding");
                    padded_words += 1;
                }
            }
        }
        if points && bit && [0, header.tiles.len() / 2, header.tiles.len() - 1].contains(&tile_id) {
            for trial in 0..2 {
                let point: Vec<_> = (0..a + b)
                    .map(|k| {
                        let v = (salt as u64 + 17)
                            .wrapping_mul(0x9e3779b97f4a7c15)
                            .wrapping_add(
                                (tile_id as u64 + 1) * 31337
                                    + (k as u64 + 1) * 7919
                                    + trial * 104729,
                            );
                        F128::new(v, v.rotate_left(23) ^ 0x7317512efdae)
                    })
                    .collect();
                let native_low = lut(&point[..6]);
                let high = eq(&point[6..]);
                let mut native_value = F128::ZERO;
                for (j, &w) in words[base / 64..base / 64 + width * n].iter().enumerate() {
                    native_value += high[j] * word_at_point(w, &native_low);
                }
                let (bit_point, visit_point, word_point) = if native_words {
                    (&point[..6], &point[6..6 + b], &point[6 + b..])
                } else {
                    (&point[b..b + 6], &point[..b], &point[b + 6..])
                };
                let bit_weights = lut(bit_point);
                let visits = eq(visit_point);
                let columns = eq(word_point);
                let mut logical_value = F128::ZERO;
                for j in 0..width {
                    for i in 0..n {
                        let w = frames[cid][y + i].get(x0 + j).copied().unwrap_or(0);
                        logical_value += columns[j] * visits[i] * word_at_point(w, &bit_weights);
                    }
                }
                assert_eq!(
                    native_value, logical_value,
                    "off-cube source mapping mismatch"
                );
                point_records.push(json!({"tile":tile_id,"trial":trial,"dimensions":a+b,"native":format!("{native_value:?}"),"logical":format!("{logical_value:?}")}));
            }
        }
    }
    assert!(
        seen.iter().flatten().flatten().all(|&v| v),
        "unmapped logical source word"
    );
    assert_eq!(decoded, *frames);
    Ok(
        json!({"logical_frames_sha256":fhash(&decoded),"decoded_logical_words":decoded_words,"checked_zero_padding_words":padded_words,"off_cube_points_checked":point_records.len(),"off_cube_points":point_records,"native_bit_order":if native_words{"x_low6,y,x_high"}else{"y,x"},"word_tiles":"unchanged word-column form","independent":true}),
    )
}
