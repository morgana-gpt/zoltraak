//! No-Keccak programs retain permutation-side-id 17 and exact proof streams.
use rcs::word_chiplets::{
    matrix::{AffineWord, ComponentMatrix},
    permutation::{ComponentPorts, PermutationPlan, SchemaId, Side, TuplePort, TupleSchema},
    protocol::WordProgram,
    tiling::{ChipletId, ComponentImages},
};
use serde_json::json;
use std::path::PathBuf;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> Outcome<()> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if out.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut valid = 0;
    let mut rejected = 0;
    for n in [0, 3, 65] {
        for bypass in [false, true] {
            let plan = PermutationPlan::new(
                vec![TupleSchema {
                    id: SchemaId(0),
                    words: 1,
                }],
                vec![ComponentPorts {
                    witness_words: 0,
                    tuples: Side::ALL
                        .into_iter()
                        .map(|side| TuplePort {
                            side,
                            schema: SchemaId(0),
                            fields: vec![AffineWord::new(7, std::iter::empty())],
                        })
                        .collect(),
                }],
                vec![n],
                [vec![], vec![]],
                [ChipletId(17), ChipletId(18)],
            )?;
            let component = ComponentImages {
                matrix: ComponentMatrix {
                    witness_words: 0,
                    rows: vec![],
                },
                invocations: vec![],
            };
            let key = WordProgram::new_with_permutation(vec![component], vec![n], plan)?;
            let key = if bypass {
                key.with_staged_native_bypass()
            } else {
                key.with_staged_opening()
            };
            let frames = vec![vec![vec![]; n as usize]];
            let proof = key.prove(&frames)?;
            assert!(key.verify(&proof), "side17 {n}/{bypass}");
            std::fs::write(out.join(format!("n{n}-bypass{bypass}.proof")), &proof)?;
            let mut trailing = proof;
            trailing.push(0);
            assert!(!key.verify(&trailing));
            rejected += 1;
            valid += 1;
        }
    }
    let report = json!({"scope":"actual no-Keccak permutation-side-id-17 full proofs, original staged and native-bypass keys","valid_full_proofs":valid,"trailing_rejections":rejected});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
