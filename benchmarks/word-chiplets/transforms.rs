//! End-to-end transport and commitment coverage for the shared byte selector.
//! Historical dedicated shifts are exercised only by their frozen runner.
use rcs::word_chiplets::{matrix::*, protocol::*, tiling::*};
use serde_json::{Value, json};

pub fn run() -> Result<Value, Box<dyn std::error::Error>> {
    let source = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 6,
            rows: (0..6).map(AffineWord::column).collect(),
        },
        invocations: vec![Invocation {
            chiplet: CODE_BYTE,
            image_rows: (0..6).collect(),
        }],
    };
    let mut cases = Vec::new();
    let mut negative_controls = 0;
    for count in [0u32, 1, 3, 65] {
        let frames: Vec<_> = (0..u64::from(count))
            .map(|i| {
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
            })
            .collect();
        let program = WordProgram::new(vec![source.clone()], vec![count])?;
        let (proof, profile) = program.prove_profiled(&[frames.clone()])?;
        assert!(
            program.verify(&proof),
            "byte selector proof failed at count={count}"
        );
        if count > 0 {
            for (port, bit) in [(5, 0), (5, 8), (4, 5)] {
                let mut wrong = frames.clone();
                wrong[0][port] ^= 1u64 << bit;
                if let Ok(proof) = program.prove(&[wrong]) {
                    assert!(!program.verify(&proof), "invalid byte selector accepted");
                }
                negative_controls += 1;
            }
        }
        cases.push(
            json!({"chiplet":CODE_BYTE,"count":count,"proof_bytes":proof.len(),"profile":profile}),
        );
    }
    Ok(
        json!({"scope":"complete committed-word byte selection; diagnostic correctness runs, not comparative benchmarks",
        "verified_cases":cases,"negative_controls_rejected":negative_controls}),
    )
}
