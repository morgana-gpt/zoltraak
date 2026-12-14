//! Read the compact Q section directly from qblob.s as data. Never assemble it.
use super::Edge;
use std::{collections::HashSet, fs};

fn checksum(bytes: &[u8]) -> u64 {
    let mut h = 0x243f6a8885a308d3 ^ bytes.len() as u64;
    let (words, rest) = bytes.as_chunks::<8>();
    let step = |h: u64, w: &[u8]| {
        (h ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(0x9e3779b97f4a7c15)
    };
    for w in words {
        h = step(h, w).rotate_left(29);
    }
    let mut tail = [0; 8];
    tail[..rest.len()].copy_from_slice(rest);
    step(h, &tail)
}

pub fn from_asm(path: &str) -> (super::Roots, Vec<(u64, u64)>, bool) {
    let text = fs::read_to_string(path).unwrap();
    let (_, body) = text.split_once("\nlvm6_qblob:\n").unwrap();
    let (body, len) = body.split_once("\nlvm6_qblob_len:\n").unwrap();
    let n: usize = len
        .trim_start()
        .strip_prefix(".quad")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let mut data = Vec::new();
    for l in body.lines().filter_map(|l| l.trim().strip_prefix(".quad")) {
        for v in l.split(',') {
            let word = u64::from_str_radix(v.trim().strip_prefix("0x").unwrap(), 16).unwrap();
            data.extend_from_slice(&word.to_le_bytes());
        }
    }
    assert_eq!(data.len(), n.next_multiple_of(8));
    data.truncate(n);
    assert_eq!(&data[..7], b"LVM6QC2");
    assert!(matches!(data[7], 0x53 | 0x11));
    let payload = &data[88..];
    assert_eq!(
        u64::from_le_bytes(data[80..88].try_into().unwrap()),
        payload.len() as u64
    );
    let hash = checksum(payload);
    assert_eq!(data[72..80], hash.to_le_bytes());
    let mut it = payload.iter().copied();
    let mut read = || {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = it.next().unwrap();
            assert!(shift < 63 || b <= 1);
            v |= ((b & 127) as u64) << shift;
            if b < 128 {
                return v;
            }
        }
        panic!("oversized varint")
    };
    for _ in 0..4 * read() {
        read();
    }
    // A unique ID preserves exact equality of both limbs, including all non-unit scalars.
    let coeffs: Vec<_> = (0..read()).map(|_| (read(), read())).collect();
    assert_eq!(coeffs.iter().collect::<HashSet<_>>().len(), coeffs.len());
    assert!(!coeffs.contains(&(0, 0)));
    let count = read();
    let mut roots: [Vec<Edge>; 4] = Default::default();
    let (mut x, mut y) = (0, 0i64);
    let mut prev = None;
    for _ in 0..count {
        let a = read();
        x += a >> 2;
        let v = read();
        y += ((v >> 1) as i64) ^ -((v & 1) as i64);
        let o = (a & 3) as usize;
        assert!(x < 1 << 20 && (0..1 << 21).contains(&y));
        assert!(prev.is_none_or(|p| p < (x, o, y)));
        prev = Some((x, o, y));
        let c = read();
        assert!(c < coeffs.len() as u64);
        roots[o].push(Edge {
            x: x as u32,
            y: y as u32,
            id: c as u32,
        });
    }
    println!(
        "tag={:02x} checksum={hash:016x} entries={count} coefficients={} A,B,D,W={:?}",
        data[7],
        coeffs.len(),
        roots.each_ref().map(Vec::len)
    );
    (roots, coeffs, data[7] == 0x53)
}
