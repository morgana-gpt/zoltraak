//! Isolated serial RingMap/Add-claim arithmetic, using the unchanged runtime.
//! This is not a complete proof benchmark or a Fiat–Shamir timing experiment.
use rcs::{
    E,
    word_chiplets::{add64::AddWordClaims, bit_bridge::RingMap},
};
use serde_json::json;
use std::{hint::black_box, path::PathBuf, time::Instant};
const ITERATIONS: usize = 64;
fn value(seed: usize) -> E {
    E::new(
        (seed as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15),
        (seed as u64 + 3).wrapping_mul(0xd1b54a32d192ed03),
    )
}
struct Input {
    challenges: [E; 16],
    raw: [[E; 64]; 5],
    scales: [E; 5],
    point: Vec<E>,
}
fn combined(input: &Input) -> [E; 64] {
    std::array::from_fn(|i| {
        input
            .raw
            .iter()
            .zip(input.scales)
            .map(|(bits, scale)| scale * bits[i])
            .sum()
    })
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 1 {
        return Err("OUTPUT_JSON".into());
    }
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut observations = vec![];
    for round in 0..4 {
        let inputs: Vec<_> = (0..ITERATIONS)
            .map(|sample| {
                let seed = round * ITERATIONS + sample;
                let mut raw = std::array::from_fn(|port| {
                    std::array::from_fn(|bit| value(seed * 4096 + 64 * port + bit))
                });
                // Synthetic slices retain the canonical affine carrier relation:
                // outgoing has only its low bit; residual is A XOR B XOR Sum.
                // Only the residual's low bit is zero, not its upper carries.
                raw[3] = [E::ZERO; 64];
                raw[3][0] = value(seed + 911);
                raw[2][0] = raw[0][0] + raw[1][0];
                raw[4] = std::array::from_fn(|bit| raw[0][bit] + raw[1][bit] + raw[2][bit]);
                Input {
                    challenges: std::array::from_fn(|i| value(seed * 32 + i)),
                    raw,
                    scales: std::array::from_fn(|i| value(seed * 23 + i + 777)),
                    point: (0..16).map(|i| value(seed * 19 + i + 1337)).collect(),
                }
            })
            .collect();
        // Preparation for the other isolated stages is outside their timers.
        let maps: Vec<_> = inputs
            .iter()
            .map(|input| RingMap::from_challenges(input.challenges))
            .collect();
        let slices: Vec<_> = inputs.iter().map(combined).collect();
        for stage in [
            "map_from_challenges",
            "combined_port_slices",
            "ring_target",
            "five_word_functionals",
            "add_claim_block",
        ] {
            let started = Instant::now();
            for ((input, map), slices) in inputs.iter().zip(&maps).zip(&slices) {
                match stage {
                    "map_from_challenges" => {
                        black_box(RingMap::from_challenges(black_box(input.challenges)));
                    }
                    "combined_port_slices" => {
                        black_box(combined(black_box(input)));
                    }
                    "ring_target" => {
                        black_box(map.target(black_box(slices)));
                    }
                    "five_word_functionals" => {
                        let ports: Vec<_> = input
                            .scales
                            .iter()
                            .map(|&scale| map.word_functional(input.point.clone(), scale).unwrap())
                            .collect();
                        black_box(ports);
                    }
                    _ => {
                        // The exact operations of add64::claims, composed from
                        // its public helpers. No extra sampling or grinding.
                        let combined = combined(black_box(input));
                        let ports: Vec<_> = input
                            .scales
                            .iter()
                            .map(|&scale| map.word_functional(input.point.clone(), scale).unwrap())
                            .collect();
                        black_box(AddWordClaims {
                            count: 65536,
                            target: map.target(&combined),
                            ports: ports.try_into().unwrap(),
                        });
                    }
                }
            }
            let total_ms = started.elapsed().as_secs_f64() * 1000.;
            observations.push(json!({"stage":stage,"round":round,"warmup":round==0,
                "iterations":ITERATIONS,"total_ms":total_ms,"per_call_ms":total_ms/ITERATIONS as f64}));
        }
    }
    std::fs::write(
        PathBuf::from(&args[0]),
        serde_json::to_vec_pretty(&json!({
            "scope":"isolated portable serial RingMap and Add claims arithmetic; no proof or transcript cost",
            "unchanged_arithmetic_reference_source":"ca7f61532c73a9b829cf632693a5244de7cb42f1",
            "native_workers":parallel::num_threads(),"rayon_workers":rayon::current_num_threads(),
        "allocator":"system","serial_kernel":true,"synthetic_slices":true,
        "residual_carrier":"A XOR B XOR Sum, low bit zero","samples":observations,
        }))?,
    )?;
    Ok(())
}
