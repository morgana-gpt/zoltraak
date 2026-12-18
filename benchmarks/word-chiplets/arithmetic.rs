//! Complete commitment/protocol checks for the new word arithmetic families.
//! This executable checks implementation behavior; it is not a Lean theorem.
use rcs::word_chiplets::{matrix::*, protocol::*, relations::AddBoundary, tiling::*};
use serde_json::{Value, json};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn identity(chiplet: ChipletId, ports: u32) -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: ports,
            rows: (0..ports).map(AffineWord::column).collect(),
        },
        invocations: vec![Invocation {
            chiplet,
            image_rows: (0..ports).collect(),
        }],
    }
}

fn accepted(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> Outcome<usize> {
    let proof = program.prove(frames)?;
    assert!(
        program.verify(&proof),
        "valid arithmetic execution rejected"
    );
    let mut trailing = proof.clone();
    trailing.push(0);
    assert!(!program.verify(&trailing), "trailing proof data accepted");
    Ok(proof.len())
}

fn rejected(program: &WordProgram, frames: &[Vec<Vec<u64>>]) -> Outcome<()> {
    if let Ok(proof) = program.prove(frames) {
        assert!(
            !program.verify(&proof),
            "invalid arithmetic execution accepted"
        );
    }
    Ok(())
}

pub fn run() -> Outcome<Value> {
    let mut cases = Vec::new();
    let mut negative_controls = 0usize;
    for expected_initial in [None, Some(0u64), Some(1u64)] {
        let residual = expected_initial.map_or_else(AffineWord::default, |carry| {
            AffineWord::new(
                carry,
                (0..3).map(|column| WordTerm {
                    column,
                    coefficient: 1,
                }),
            )
        });
        let component = ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 4,
                rows: vec![
                    AffineWord::column(0),
                    AffineWord::column(1),
                    AffineWord::column(2),
                    AffineWord::column(3),
                    residual,
                ],
            },
            invocations: vec![Invocation {
                chiplet: ADD_CARRY,
                image_rows: (0..5).collect(),
            }],
        };
        for count in [0u32, 1, 3, 65] {
            let frames: Vec<_> = (0..u64::from(count))
                .map(|i| {
                    let a = if i % 3 == 0 {
                        u64::MAX
                    } else {
                        i.wrapping_mul(0x9e3779b97f4a7c15)
                    };
                    let b = i.wrapping_mul(0xd1b54a32d192ed03) ^ 1;
                    let carry = expected_initial.unwrap_or(i & 1);
                    let total = u128::from(a) + u128::from(b) + u128::from(carry);
                    vec![
                        a,
                        b,
                        total as u64,
                        (total >> 64) as u64 | 0xfedcba9876543210,
                    ]
                })
                .collect();
            let program = WordProgram::new(vec![component.clone()], vec![count])?;
            let bytes = accepted(&program, &[frames.clone()])?;
            negative_controls += 1;
            if count > 0 {
                for (port, bit) in [(2, 1), (3, 0)] {
                    let mut wrong = frames.clone();
                    wrong[0][port] ^= 1u64 << bit;
                    rejected(&program, &[wrong])?;
                    negative_controls += 1;
                }
                if expected_initial.is_some() {
                    // At MAX+1 the opposite initial carry preserves every
                    // carry transition, but violates the source residual bit.
                    let mut wrong = frames.clone();
                    wrong[0][2] ^= 1;
                    rejected(&program, &[wrong])?;
                    negative_controls += 1;
                }
            }
            cases.push(
                json!({"family":"uniform_add64","expected_initial":expected_initial,
                "count":count,"committed_words":program.committed_words(),"proof_bytes":bytes}),
            );
        }
    }

    // A 256-bit sum links carries by affine views of the next committed limb;
    // there are twelve data words plus one discarded final-carry carrier.
    let mut rows = Vec::new();
    let mut invocations = Vec::new();
    for limb in 0..4u32 {
        let next = if limb == 3 {
            AffineWord::default()
        } else {
            AffineWord::new(
                0,
                [limb + 1, limb + 5, limb + 9].map(|column| WordTerm {
                    column,
                    coefficient: 1,
                }),
            )
        };
        let first = rows.len() as u32;
        let residual = if limb == 0 {
            AffineWord::new(
                0,
                [limb, limb + 4, limb + 8].map(|column| WordTerm {
                    column,
                    coefficient: 1,
                }),
            )
        } else {
            AffineWord::default()
        };
        let outgoing = if limb < 3 {
            next
        } else {
            AffineWord::column(12)
        };
        rows.extend([
            AffineWord::column(limb),
            AffineWord::column(limb + 4),
            AffineWord::column(limb + 8),
            outgoing,
            residual,
        ]);
        invocations.push(Invocation {
            chiplet: ADD_CARRY,
            image_rows: (first..first + 5).collect(),
        });
    }
    let component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 13,
            rows,
        },
        invocations,
    };
    let frames: Vec<_> = (0..65u64)
        .map(|i| {
            let mut frame = vec![0; 13];
            let mut carry = 0u128;
            for limb in 0..4 {
                frame[limb] = u64::MAX.wrapping_sub(i.wrapping_mul((limb + 1) as u64));
                frame[limb + 4] = i.wrapping_mul(0x9e3779b97f4a7c15) ^ (limb as u64 + 1);
                let sum = u128::from(frame[limb]) + u128::from(frame[limb + 4]) + carry;
                frame[limb + 8] = sum as u64;
                carry = sum >> 64;
            }
            frame[12] = carry as u64;
            frame
        })
        .collect();
    let program = WordProgram::new(vec![component], vec![65])?;
    let bytes = accepted(&program, &[frames.clone()])?;
    let mut wrong = frames;
    wrong[1][9] ^= 1;
    rejected(&program, &[wrong])?;
    negative_controls += 2;
    cases.push(json!({"family":"add256_affine_carry_links","count":65,
        "committed_words":program.committed_words(),"proof_bytes":bytes}));

    for count in [1u32, 3, 63, 64, 65, 129, 257] {
        let frames: Vec<_> = (0..count as u64)
            .map(|i| {
                let a = i.wrapping_mul(0x1234567) & ((1 << 21) - 1);
                let b = ((1 << 21) - 1) ^ (i & 0x1fffff);
                vec![a, b, a * b]
            })
            .collect();
        let program = WordProgram::new(vec![identity(NARROW_MUL21, 3)], vec![count])?;
        let bytes = accepted(&program, &[frames.clone()])?;
        for (port, bit) in [(2, 0), (0, 21), (1, 63), (2, 42)] {
            let mut wrong = frames.clone();
            wrong[0][port] ^= 1u64 << bit;
            rejected(&program, &[wrong])?;
            negative_controls += 1;
        }
        negative_controls += 1;
        cases.push(json!({"family":"narrow_mul21","count":count,
            "committed_words":program.committed_words(),"proof_bytes":bytes}));
    }

    for (id, retained) in [(MASK_LOW_PREFIX, false), (MASK_LEFT_RETAINED, true)] {
        for count in [1u32, 3, 64, 65] {
            let frames: Vec<_> = (0..count as u64)
                .map(|i| {
                    let amount = i & 63;
                    let bits = if retained { 64 - amount } else { amount };
                    vec![
                        amount,
                        if bits == 64 {
                            u64::MAX
                        } else {
                            (1u64 << bits) - 1
                        },
                    ]
                })
                .collect();
            let program = WordProgram::new(vec![identity(id, 2)], vec![count])?;
            let bytes = accepted(&program, &[frames.clone()])?;
            for (port, bit) in [(1, 0), (1, 63), (0, 6)] {
                let mut wrong = frames.clone();
                wrong[0][port] ^= 1u64 << bit;
                rejected(&program, &[wrong])?;
                negative_controls += 1;
            }
            negative_controls += 1;
            cases.push(
                json!({"family":if retained {"left_retained_mask64"} else {"low_prefix_mask64"},
                "count":count,"committed_words":program.committed_words(),"proof_bytes":bytes}),
            );
        }
    }
    Ok(
        json!({"scope":"complete same-transcript arithmetic, matrix/tiling and WHIR integration; correctness run, not a performance comparison",
        "verified_cases":cases,"negative_controls_rejected":negative_controls}),
    )
}
