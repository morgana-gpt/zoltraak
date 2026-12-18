//! Complete shared-commitment finite tuple matching, including unequal sides.
//! This checks bus matching, not RAM semantics or call termination.
use rcs::word_chiplets::{matrix::*, permutation::*, protocol::*, tiling::*};
use serde_json::{Value, json};
fn source() -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 3,
            rows: (0..3).map(AffineWord::column).collect(),
        },
        invocations: vec![Invocation {
            chiplet: BIT_AND,
            image_rows: vec![0, 1, 2],
        }],
    }
}
fn tuple(side: Side) -> ComponentPorts {
    ComponentPorts {
        witness_words: 3,
        tuples: vec![TuplePort {
            side,
            schema: SchemaId(19),
            fields: vec![AffineWord::column(0), AffineWord::column(1)],
        }],
    }
}
fn frame(index: u64) -> Vec<u64> {
    let key = index.wrapping_mul(0x9e3779b97f4a7c15);
    let value = (index + 1).wrapping_mul(0xd1b54a32d192ed03);
    vec![key, value, key & value]
}
fn plan(counts: Vec<u32>, boundary: [Vec<PublicTuple>; 2]) -> rcs::Result<PermutationPlan> {
    PermutationPlan::new(
        vec![TupleSchema {
            id: SchemaId(19),
            words: 2,
        }],
        vec![tuple(Side::Send), tuple(Side::Receive)],
        counts,
        boundary,
        [ChipletId(3), ChipletId(4)],
    )
}
pub fn run() -> Result<Value, Box<dyn std::error::Error>> {
    let sources = vec![source(), source()];
    let mut cases = Vec::new();
    let mut negatives = 0;
    for count in [0u32, 1, 3, 63, 64, 65, 129] {
        for unequal in [false, true] {
            if count == 0 && unequal {
                continue;
            }
            let received = count - u32::from(unequal);
            let counts = vec![count, received];
            let boundary = if unequal {
                let row = frame(u64::from(count - 1));
                [
                    vec![],
                    vec![PublicTuple {
                        schema: SchemaId(19),
                        fields: row[..2].to_vec(),
                    }],
                ]
            } else {
                [vec![], vec![]]
            };
            let program = WordProgram::new_with_permutation(
                sources.clone(),
                counts.clone(),
                plan(counts.clone(), boundary.clone())?,
            )?;
            let frames = vec![
                (0..u64::from(count)).map(frame).collect::<Vec<_>>(),
                (0..u64::from(received))
                    .rev()
                    .map(frame)
                    .collect::<Vec<_>>(),
            ];
            let (proof, profile) = program.prove_profiled(&frames)?;
            assert!(
                program.verify(&proof),
                "valid tuple matching rejected count={count} unequal={unequal}"
            );
            if received > 0 {
                let mut wrong = frames.clone();
                wrong[1][0][1] ^= 1;
                wrong[1][0][2] = wrong[1][0][0] & wrong[1][0][1];
                let proof = program.prove(&wrong)?;
                assert!(!program.verify(&proof), "unmatched tuple accepted");
                negatives += 1;
            }
            let mut extra = proof.clone();
            extra.push(0);
            assert!(!program.verify(&extra));
            negatives += 1;
            let mut changed_boundary = boundary;
            changed_boundary[0].push(PublicTuple {
                schema: SchemaId(19),
                fields: vec![0, 1],
            });
            let changed = WordProgram::new_with_permutation(
                sources.clone(),
                counts.clone(),
                plan(counts.clone(), changed_boundary)?,
            )?;
            assert!(!changed.verify(&proof));
            negatives += 1;
            let mut changed_counts = counts.clone();
            changed_counts[0] += 1;
            assert!(
                WordProgram::new_with_permutation(
                    sources.clone(),
                    changed_counts,
                    plan(counts, [vec![], vec![]])?
                )
                .is_err()
            );
            negatives += 1;
            cases.push(json!({"send":count,"receive":received,"public_boundary_tuples":u32::from(unequal),"proof_bytes":proof.len(),"profile":profile}));
        }
    }
    let mut rogue = sources.clone();
    rogue[1].invocations[0].chiplet = ChipletId(3);
    assert!(
        WordProgram::new_with_permutation(rogue, vec![1, 0], plan(vec![1, 0], [vec![], vec![]])?)
            .is_err()
    );
    negatives += 1;
    Ok(
        json!({"scope":"complete arithmetic plus mandatory typed tuple matching and shared WHIR; no resource protocol or termination claim",
        "verified_cases":cases,"negative_controls_rejected":negatives}),
    )
}
