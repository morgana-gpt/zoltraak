//! End-to-end transport/commitment coverage for shared byte and shift families.
use rcs::word_chiplets::{matrix::*, protocol::*, tiling::*};
use serde_json::{Value, json};

pub fn run() -> Result<Value, Box<dyn std::error::Error>> {
    let mut cases = Vec::new();
    let mut negative_controls = 0;
    for (id, ports) in [(SHIFT_LEFT, 3u32), (SHIFT_RIGHT, 3), (CODE_BYTE, 6)] {
        let source = ComponentImages {
            matrix: ComponentMatrix {
                witness_words: ports,
                rows: (0..ports).map(AffineWord::column).collect(),
            },
            invocations: vec![Invocation {
                chiplet: id,
                image_rows: (0..ports).collect(),
            }],
        };
        for count in [0u32, 1, 3, 65] {
            let frames: Vec<_> = (0..u64::from(count))
                .map(|i| {
                    if id == CODE_BYTE {
                        let mut frame: Vec<_> = (0..4u64)
                            .map(|word| {
                                (i + 1)
                                    .wrapping_mul(0x9e3779b97f4a7c15)
                                    .rotate_left(11 * word as u32)
                                    ^ word.wrapping_mul(0xd1b54a32d192ed03)
                            })
                            .collect();
                        let index = if i == 0 { 31 } else { i & 31 };
                        let value = (frame[index as usize / 8] >> (8 * (index % 8))) & 255;
                        frame.extend([index, value]);
                        frame
                    } else {
                        let amount = if i == 0 { 63 } else { i & 63 };
                        let value = (i + 1).wrapping_mul(0x9e3779b97f4a7c15) ^ u64::MAX;
                        vec![
                            amount,
                            value,
                            if id == SHIFT_LEFT {
                                value << amount
                            } else {
                                value >> amount
                            },
                        ]
                    }
                })
                .collect();
            let program = WordProgram::new(vec![source.clone()], vec![count])?;
            let (proof, profile) = program.prove_profiled(&[frames.clone()])?;
            assert!(
                program.verify(&proof),
                "transform proof failed id={id:?}, count={count}"
            );
            if count > 0 {
                let mutations = if id == CODE_BYTE {
                    vec![(5, 0), (5, 8), (4, 5)]
                } else {
                    vec![(2, 0), (0, 6)]
                };
                for (port, bit) in mutations {
                    let mut wrong = frames.clone();
                    wrong[0][port] ^= 1u64 << bit;
                    if let Ok(proof) = program.prove(&[wrong]) {
                        assert!(!program.verify(&proof), "invalid transform accepted");
                    }
                    negative_controls += 1;
                }
            }
            cases.push(json!({"chiplet":id,"count":count,
                "proof_bytes":proof.len(),"profile":profile}));
        }
    }
    Ok(
        json!({"scope":"complete committed-word transform executions; timing fields are diagnostic single runs, not a comparative benchmark",
        "verified_cases":cases,"negative_controls_rejected":negative_controls}),
    )
}
