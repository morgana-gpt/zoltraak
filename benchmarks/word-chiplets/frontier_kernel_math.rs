//! Actual first-bind kernel versus independently evaluated dense word weights.
//! Source extraction omits only the unchanged first packed response helper.
pub use rcs::E;
#[path = "../../src/word_chiplets/weight_table.rs"]
mod weight_table;
mod check {
    use crate::weight_table;
    mod actual {
        include!(env!("FRONTIER_KERNEL_SOURCE"));
    }
    mod staged_prefix {
        use primitives::field::F128;
        pub enum Values {
            Field(Vec<F128>),
        }
        pub struct Pair {
            pub weights: Vec<F128>,
            pub values: Values,
        }
        impl Pair {
            pub fn field(weights: Vec<F128>, values: Vec<F128>) -> Self {
                Self {
                    weights,
                    values: Values::Field(values),
                }
            }
        }
    }
    use actual::{EqualityPrefixCache, PackedFrontierPort};
    use primitives::field::{F64, F128};
    use rcs::{
        E,
        word_chiplets::{
            bit_bridge::RingMap, factored::ImageTerm, functional::Rank1Term, tiling::ChipletId,
        },
    };
    fn e(seed: u64) -> E {
        E::new(
            seed.wrapping_mul(0x9e3779b97f4a7c15),
            seed.wrapping_mul(0xd1b54a32d192ed03),
        )
    }
    fn native(v: E) -> F128 {
        F128::new(v.c0, v.c1)
    }
    fn eq(point: &[E], address: usize) -> E {
        point.iter().enumerate().fold(E::ONE, |a, (bit, &r)| {
            a * if address >> bit & 1 == 0 {
                E::ONE + r
            } else {
                r
            }
        })
    }
    fn quadratic(a: &[F128], b: &[F128]) -> [F128; 3] {
        let mut p = [F128::ZERO; 3];
        for i in 0..a.len().div_ceil(2) {
            let a0 = a[2 * i];
            let a1 = a.get(2 * i + 1).copied().unwrap_or(F128::ZERO);
            let b0 = b[2 * i];
            let b1 = b.get(2 * i + 1).copied().unwrap_or(F128::ZERO);
            p[0] += a0 * b0;
            p[1] += a0 * (b0 + b1) + (a0 + a1) * b0;
            p[2] += (a0 + a1) * (b0 + b1);
        }
        p
    }
    pub fn run(n: usize, extra: usize, seed: u64) -> (usize, usize) {
        let bits = n.saturating_add(1).max(1).next_power_of_two().ilog2() as usize + extra;
        let p: Vec<_> = (0..bits).map(|i| e(seed + 11 + i as u64)).collect();
        let maps: Vec<_> = (0..4)
            .map(|i| {
                RingMap::from_challenges(std::array::from_fn(|j| e(seed + 101 + 31 * i + j as u64)))
            })
            .collect();
        let mut points = vec![p.clone(); 4];
        if bits > 0 {
            points[1][0] += E::ONE;
            points[3][bits - 1] += E::ONE;
        }
        let lengths = [n, n, n + 1, n];
        let words: Vec<Vec<_>> = lengths
            .iter()
            .enumerate()
            .map(|(port, &len)| {
                (0..len)
                    .map(|i| {
                        (i as u64 + seed + 1)
                            .wrapping_mul(0x632be59bd9b4e019)
                            .rotate_left((7 * port) as u32)
                    })
                    .collect()
            })
            .collect();
        let terms: Vec<Vec<_>> = (0..4)
            .map(|port| {
                let alpha = if port == 3 {
                    E::ZERO
                } else {
                    e(seed + 301 + port as u64)
                };
                let mut out = vec![ImageTerm::Additive {
                    chiplet: ChipletId(1),
                    port: port as u16,
                    scale: e(seed + 401 + port as u64),
                    functional: maps[port]
                        .word_functional(points[port].clone(), alpha)
                        .unwrap(),
                }];
                if port == 1 {
                    out.push(ImageTerm::Point(Rank1Term {
                        chiplet: ChipletId(1),
                        port: port as u16,
                        scale: e(seed + 503),
                        point: p.clone(),
                    }));
                }
                out
            })
            .collect();
        let r = native(e(seed + 601));
        let mut count = 0;
        let mut hits = 0;
        for budget in [0usize, 64, 16 << 20] {
            let ports: Vec<_> = (0..4)
                .map(|port| {
                    PackedFrontierPort::new(&words[port], terms[port].iter().collect()).unwrap()
                })
                .collect();
            let mut cache = EqualityPrefixCache::with_limit(&ports, budget);
            for (port, input) in ports.into_iter().enumerate() {
                let weights: Vec<_> = (0..lengths[port])
                    .map(|i| {
                        terms[port]
                            .iter()
                            .map(|term| match term {
                                ImageTerm::Point(t) => native(t.scale * eq(&t.point, i)),
                                ImageTerm::Additive {
                                    scale, functional, ..
                                } => native(
                                    *scale * functional.apply_input(eq(functional.point(), i)),
                                ),
                            })
                            .sum::<F128>()
                    })
                    .collect();
                let expected_w: Vec<_> = (0..weights.len().div_ceil(2))
                    .map(|i| {
                        let a = weights[2 * i];
                        let b = weights.get(2 * i + 1).copied().unwrap_or(F128::ZERO);
                        a + r * (a + b)
                    })
                    .collect();
                let expected_v: Vec<_> = (0..words[port].len().div_ceil(2))
                    .map(|i| {
                        let a = words[port][2 * i];
                        let b = words[port].get(2 * i + 1).copied().unwrap_or(0);
                        F128::from(F64(a)) + r.mul_base(F64(a ^ b))
                    })
                    .collect();
                let result = input.bind_first_cached(r, &mut cache);
                let staged_prefix::Values::Field(values) = result.values;
                assert_eq!(
                    result.weights, expected_w,
                    "weight output n={n} extra={extra} port={port} budget={budget}"
                );
                assert_eq!(values, expected_v, "data output");
                assert_eq!(
                    quadratic(&result.weights, &values),
                    quadratic(&expected_w, &expected_v),
                    "full next polynomial"
                );
                count += 1;
            }
            let (h, _, peak) = cache.statistics();
            hits += h;
            assert!(peak <= budget);
        }
        (count, hits)
    }
}
fn main() {
    parallel::set_num_threads(4);
    parallel::init();
    let mut outputs = 0;
    let mut hits = 0;
    let mut cases = 0;
    for n in [0usize, 1, 2, 3, 5, 63, 64, 65, 127, 129, 513, 4097, 16385] {
        for extra in [0usize, 3] {
            let (c, h) = check::run(n, extra, 19 + cases);
            outputs += c;
            hits += h;
            cases += 1;
        }
    }
    println!(
        "{}",
        serde_json::json!({"geometries":cases,"first_bind_outputs":outputs,
        "full_next_polynomials":outputs,"observed_shared_prefix_hits":hits,"cache_budgets":[0,64,16777216]})
    );
}
