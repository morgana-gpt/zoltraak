//! Equality factors on fixed intervals of an input axis. Estimate the
//! arithmetic for the actual distinct queries, once while preparing the key.
use super::F128;
use std::collections::HashMap;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(super) struct Prefix {
    pub start: usize,
    pub end: usize,
    pub index: u128,
}

#[derive(Default)]
#[cfg_attr(
    feature = "generated-vspark",
    derive(serde::Serialize, serde::Deserialize)
)]
pub(super) struct Plan {
    slots: usize,
    tables: Vec<(usize, usize, usize)>,
    products: Vec<(u32, u32, u32)>,
    pub width: usize,
}

impl Plan {
    // Slot zero is the empty prefix. No inverses, including at Boolean points.
    fn compile(keys: &[Prefix], width: usize) -> (Self, Vec<u32>) {
        let mut plan = Self {
            slots: 1,
            width,
            ..Self::default()
        };
        let mut tables = HashMap::new();
        let mut products = HashMap::new();
        let mut wires = Vec::with_capacity(keys.len());
        for &Prefix {
            mut start,
            end,
            mut index,
        } in keys
        {
            let mut value = 0;
            while start < end {
                let bits = (end - start).min(width - start % width);
                let base = *tables.entry((start, bits)).or_insert_with(|| {
                    let offset = plan.slots;
                    plan.tables.push((start, bits, offset));
                    plan.slots += 1 << bits;
                    offset
                });
                let rhs = (base + (index as usize & ((1 << bits) - 1)))
                    .try_into()
                    .unwrap();
                value = if value == 0 {
                    rhs
                } else {
                    *products.entry((value, rhs)).or_insert_with(|| {
                        let id = plan.slots.try_into().unwrap();
                        plan.slots += 1;
                        plan.products.push((id, value, rhs));
                        id
                    })
                };
                index >>= bits;
                start += bits;
            }
            wires.push(value);
        }
        (plan, wires)
    }

    // A table of k bits takes 2^k - 1 multiplications at an ordinary
    // point. Each remaining slot except the identity holds one distinct
    // product. Use this as a proxy for both ordinary and fresh claims,
    // breaking ties by workspace. The cap bounds a single table to 1 MiB.
    fn cost(&self) -> usize {
        self.slots - 1 - self.tables.len()
    }

    pub fn best(keys: &[Prefix]) -> (Self, Vec<u32>) {
        let bits = keys.iter().map(|k| k.end).max().unwrap_or(1).clamp(1, 16);
        (1..=bits)
            .map(|k| Self::compile(keys, k))
            .min_by_key(|(p, _)| (p.cost(), p.slots))
            .unwrap()
    }

    pub fn evaluate(&self, point: &[F128], suffix: &[F128]) -> Vec<F128> {
        let split = point.len() - suffix.len();
        let mut values = vec![F128::ONE; self.slots];
        for &(start, bits, offset) in &self.tables {
            let table = &mut values[offset..offset + (1 << bits)];
            for (i, &r) in point[start..start + bits].iter().enumerate() {
                let (lo, hi) = table.split_at_mut(1 << i);
                if start + i < split {
                    for (x, y) in lo.iter_mut().zip(hi) {
                        *y = *x * r;
                        *x += *y;
                    }
                } else {
                    let s = suffix[start + i - split];
                    let a = (F128::ONE + r) * (F128::ONE + s);
                    let b = r * s;
                    for (x, y) in lo.iter_mut().zip(hi) {
                        *y = *x * b;
                        *x *= a;
                    }
                }
            }
        }
        for &(out, l, r) in &self.products {
            values[out as usize] = values[l as usize] * values[r as usize];
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_choice_tracks_the_queries() {
        let keys: Vec<_> = (0..256)
            .map(|index| Prefix {
                start: 0,
                end: 8,
                index,
            })
            .collect();
        let (sparse, _) = Plan::best(&keys[..1]);
        let (dense, _) = Plan::best(&keys);
        assert!(sparse.width < dense.width);
        assert_eq!(dense.cost(), 255);
        let (empty, slots) = Plan::best(&[]);
        assert!(slots.is_empty());
        assert_eq!(empty.cost(), 0);
    }

    #[test]
    fn arbitrary_intervals_share_products_and_accept_boolean_points() {
        let points: Vec<_> = (0..23)
            .map(|i| match i % 5 {
                0 => F128::ZERO,
                1 => F128::ONE,
                _ => F128::new(3 * i + 1, i * i),
            })
            .collect();
        let suffix = [F128::new(9, 4), F128::ONE, F128::new(2, 3)];
        let keys = [
            (0, 0, 0),
            (0, 23, 0x65_294a),
            (2, 21, 0x2_94a5),
            (2, 21, 0x2_94a5),
            (14, 23, 0x1fe),
        ]
        .map(|(start, end, index)| Prefix { start, end, index });
        for width in 1..=16 {
            let (plan, slots) = Plan::compile(&keys, width);
            assert_eq!(slots[2], slots[3]);
            let values = plan.evaluate(&points, &suffix);
            for (q, slot) in keys.iter().zip(slots) {
                let mut expected = F128::ONE;
                for i in q.start..q.end {
                    let eq = |x| {
                        if (q.index >> (i - q.start)) & 1 == 0 {
                            F128::ONE + x
                        } else {
                            x
                        }
                    };
                    expected *= eq(points[i]);
                    if i >= 20 {
                        expected *= eq(suffix[i - 20]);
                    }
                }
                assert_eq!(values[slot as usize], expected);
            }
        }
    }
}
