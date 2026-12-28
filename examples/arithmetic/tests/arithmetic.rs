use rcs::dsl::build::{BuiltComponent, BuiltProgram, Program};

fn build() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

fn run<const M: usize>(id: usize, inputs: &[u64]) -> ([u64; M], Box<[u64]>) {
    let (records, output) = witness::wg1_at(&mut (), id, inputs);
    assert_eq!(records.len(), 1);
    assert!(records[0].advice().is_empty());
    let result = writer::write(writer::allocate(
        &records,
        1,
        &writer::BalancedStaticScheduler,
    ));
    let [a, b, c] = &result.images.boolean;
    for i in 0..a.len() {
        assert_eq!(a[i] & b[i], c[i]);
    }
    (output, result.images.witness)
}

fn check_output(c: &BuiltComponent, w: &[u64], expected: &[u64]) {
    assert!(c.satisfies(w));
    let actual: Vec<_> = c
        .evaluate_outputs(w)
        .into_iter()
        .flat_map(Option::unwrap)
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn word_cost_and_invalid_carry_bits() {
    let p = build();
    let id = witness::id!(program::add_word);
    let c = &p.components[id];
    assert_eq!(c.witness.bits, 64 + 64 + 1 + 64);
    assert_eq!(c.boolean.rows.len(), 1);
    assert_eq!(c.boolean.layout.bits, 64);
    assert!(c.field.rows.is_empty());
    let (out, mut w) = run::<2>(id, &[u64::MAX, 0, 1]);
    assert_eq!(out, [0, 1]);
    check_output(c, &w, &out);
    for i in 0..64 {
        w[2] ^= 1 << i;
        assert!(!c.satisfies(&w));
        w[2] ^= 1 << i;
    }
}

#[test]
fn exhaustive_three_bit_operations() {
    let p = build();
    let id = witness::id!(program::small);
    let c = &p.components[id];
    let offsets: Vec<_> = c
        .witnesses()
        .skip(4)
        .map(|v| c.witness.offset(v.location))
        .collect();
    for x in 0..8u64 {
        for y in 0..8 {
            for bit in 0..2 {
                for z in 0..8 {
                    let (out, w) = run::<11>(id, &[x, y, bit, z]);
                    let s = x + y;
                    let d = x.wrapping_sub(y);
                    assert_eq!(
                        out,
                        [
                            (s + bit) & 7,
                            (s + bit) >> 3,
                            d.wrapping_sub(bit) & 7,
                            (x < y + bit) as u64,
                            s & 7,
                            s >> 3,
                            d & 7,
                            (x < y) as u64,
                            s & 7,
                            d & 7,
                            (x & y) | (x & z) | (y & z)
                        ]
                    );
                    check_output(c, &w, &out);
                    if z == 0 {
                        // Try every other assignment of each carry/borrow vector.
                        for &offset in &offsets[..2] {
                            for delta in 1..8 {
                                assert!(!c.satisfies(&[w[0] ^ (delta << offset)]));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn checked_operations_forbid_overflow_even_with_forged_carries() {
    let p = build();
    for (id, bits, sub) in [
        (witness::id!(program::checked_sum), 3, false),
        (witness::id!(program::checked_difference), 3, true),
        (witness::id!(program::checked_bit), 1, false),
    ] {
        let c = &p.components[id];
        let limit = 1u64 << bits;
        let offset = c
            .witnesses()
            .nth(2)
            .map(|v| {
                assert_eq!(v.location.bits, bits - 1);
                c.witness.offset(v.location)
            })
            .unwrap_or(0);
        assert_eq!(c.witnesses().count(), if bits == 1 { 2 } else { 3 });
        for x in 0..limit {
            for y in 0..limit {
                let (records, [value]) = witness::wg1_at::<1>(&mut (), id, &[x, y]);
                let result = writer::write(writer::allocate(
                    &records,
                    1,
                    &writer::BalancedStaticScheduler,
                ));
                let w = result.images.witness[0];
                let valid = if sub { x >= y } else { x + y < limit };
                assert_eq!(
                    value,
                    (if sub { x.wrapping_sub(y) } else { x + y }) & (limit - 1)
                );
                for delta in 0..limit / 2 {
                    assert_eq!(c.satisfies(&[w ^ (delta << offset)]), valid && delta == 0);
                }
            }
        }
    }
}

#[test]
fn multiword_carry_and_borrow_with_partial_top_limb() {
    let p = build();
    let id = witness::id!(program::wide);
    let c = &p.components[id];
    let mut seed = 0x5168_cfed_42ae_c321u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for i in 0..258 {
        let input = match i {
            0 => [u64::MAX, u64::MAX, 1, 0, 0, 0, 1],
            1 => [0, 0, 0, u64::MAX, u64::MAX, 1, 1],
            _ => [
                next(),
                next(),
                next() & 1,
                next(),
                next(),
                next() & 1,
                next() & 1,
            ],
        };
        let [a, b, h, d, e, k, bit] = input;
        let x = a as u128 | ((b as u128) << 64);
        let y = d as u128 | ((e as u128) << 64);
        let (s, carry) = x.carrying_add(y, bit != 0);
        let (diff, borrow) = x.borrowing_sub(y, bit != 0);
        let top = h + k + carry as u64;
        let rhs = k + borrow as u64;
        let (out, w) = run::<8>(id, &input);
        assert_eq!(
            out,
            [
                s as u64,
                (s >> 64) as u64,
                top & 1,
                top >> 1,
                diff as u64,
                (diff >> 64) as u64,
                (h ^ rhs) & 1,
                (h < rhs) as u64
            ]
        );
        check_output(c, &w, &out);
    }
}

#[test]
fn checked_add_and_sub_share_linear_maps() {
    use rcs::dsl::build::Image;
    let matrices = witness::vspark::PROGRAM.load();
    let add = &matrices.components[witness::id!(program::checked_sum)];
    let sub = &matrices.components[witness::id!(program::checked_difference)];
    // Complementing x for subtraction changes only A's affine constant.
    for i in 0..3 {
        let a = add.map(Image::Boolean(i));
        let b = sub.map(Image::Boolean(i));
        assert_eq!(a.matrix(), b.matrix());
        assert_eq!(a.constant() != b.constant(), i == 0);
    }
}
