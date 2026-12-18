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
    for bind_initial in [false, true] {
        for bind_outgoing in [false, true] {
            let boundary = AddBoundary {
                bind_initial,
                bind_outgoing,
            };
            let component = identity(addition_chiplet(boundary), boundary.ports() as u32);
            for count in [0u32, 1, 3, 65] {
                let frames: Vec<_> = (0..count as u64)
                    .map(|i| {
                        let a = if i % 3 == 0 {
                            u64::MAX
                        } else {
                            i.wrapping_mul(0x9e3779b97f4a7c15)
                        };
                        let b = i.wrapping_mul(0xd1b54a32d192ed03) ^ 1;
                        let carry = i & 1;
                        let total = u128::from(a) + u128::from(b) + u128::from(carry);
                        let mut ports = vec![a, b, total as u64];
                        // Carry-word upper bits are deliberately non-Boolean.
                        if bind_initial {
                            ports.push(carry | 0xfedcba9876543210);
                        }
                        if bind_outgoing {
                            ports.push((total >> 64) as u64 | 0x123456789abcdef0);
                        }
                        ports
                    })
                    .collect();
                let program = WordProgram::new(vec![component.clone()], vec![count])?;
                let bytes = accepted(&program, &[frames.clone()])?;
                negative_controls += 1;
                if count > 0 {
                    let mut wrong = frames.clone();
                    wrong[0][2] ^= 2;
                    rejected(&program, &[wrong])?;
                    negative_controls += 1;
                    for port in [boundary.initial_port(), boundary.outgoing_port()]
                        .into_iter()
                        .flatten()
                    {
                        let mut wrong = frames.clone();
                        wrong[0][port] ^= 1;
                        rejected(&program, &[wrong])?;
                        negative_controls += 1;
                    }
                }
                cases.push(json!({"family":"add64","bind_initial":bind_initial,
                    "bind_outgoing":bind_outgoing,"count":count,
                    "committed_words":program.committed_words(),"proof_bytes":bytes}));
            }
        }
    }

    // A 256-bit sum links carries by affine views of the next committed limb;
    // there are twelve primary words and no committed carry-vector words.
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
        rows.extend([
            AffineWord::column(limb),
            AffineWord::column(limb + 4),
            AffineWord::column(limb + 8),
        ]);
        if limb == 0 {
            rows.push(AffineWord::default());
        }
        if limb < 3 {
            rows.push(next);
        }
        invocations.push(Invocation {
            chiplet: addition_chiplet(AddBoundary {
                bind_initial: limb == 0,
                bind_outgoing: limb < 3,
            }),
            image_rows: (first..rows.len() as u32).collect(),
        });
    }
    let component = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 12,
            rows,
        },
        invocations,
    };
    let frames: Vec<_> = (0..65u64)
        .map(|i| {
            let mut frame = vec![0; 12];
            let mut carry = 0u128;
            for limb in 0..4 {
                frame[limb] = u64::MAX.wrapping_sub(i.wrapping_mul((limb + 1) as u64));
                frame[limb + 4] = i.wrapping_mul(0x9e3779b97f4a7c15) ^ (limb as u64 + 1);
                let sum = u128::from(frame[limb]) + u128::from(frame[limb + 4]) + carry;
                frame[limb + 8] = sum as u64;
                carry = sum >> 64;
            }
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
