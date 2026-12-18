//! Authenticated public calls through the exported word DSL Keccak callable.
use rcs::dsl::word::{
    self, AuxiliaryKind, Signature,
    link::{self, Boundary, PublicCall},
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("KECCAK_SOURCE_JSON REPORT_JSON".into());
    }
    let artifact_directory = Path::new(&args[1]).parent().ok_or("report directory")?;
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(sources.len(), 1);
    let source = &sources[0];
    assert_eq!(source.source().inputs.len(), 25);
    assert_eq!(source.source().instructions[0].results.len(), 25);
    assert_eq!(source.witness_words(), 75);
    assert_eq!(source.chiplets().len(), 1);
    assert_eq!(source.chiplets()[0].signature, Signature::KeccakF);
    assert_eq!(source.images()?.matrix.rows.len(), 75);
    let midpoints = source
        .layout()
        .iter()
        .filter_map(|word| match word.auxiliary_kind {
            Some(AuxiliaryKind::KeccakMidpoint { lane }) => {
                assert!(word.name.is_none());
                Some((lane, word.column as usize))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(midpoints.len(), 25);
    let mut reports = Vec::new();
    let mut complete_forgery_rejections = 0;
    for (count, mode) in [(1, "dense"), (3, "direct"), (3, "native_bypass")] {
        let mut frames = Vec::new();
        let mut calls = Vec::new();
        for index in 0..count {
            let input = std::array::from_fn::<_, 25, _>(|lane| {
                ((index * 25 + lane) as u64).wrapping_mul(0x9e3779b97f4a7c15)
            });
            let mut output = input;
            keccak256::keccak_f(&mut output);
            let execution = source.generate(&input)?;
            assert_eq!(execution.source_trace.len(), 50);
            assert_eq!(execution.outputs, output);
            assert_eq!(execution.returns, output);
            frames.push(execution.frame);
            calls.push(PublicCall {
                callee: "keccak_f1600".into(),
                arguments: input.to_vec(),
                results: output.to_vec(),
            });
        }
        let program = link::program(
            &sources,
            &[count as u32],
            &Boundary {
                calls,
                ..Default::default()
            },
        )?;
        let program = match mode {
            "direct" => program.with_factored_opening(),
            "native_bypass" => program.with_staged_native_bypass(),
            _ => program,
        };
        let frames = vec![frames];
        let proof = program.prove(&frames)?;
        assert!(program.verify(&proof));
        std::fs::write(
            artifact_directory.join(format!("{mode}-{count}.proof")),
            &proof,
        )?;
        let mut bad = frames.clone();
        bad[0][0][midpoints[7].1] ^= 1 << 17;
        assert!(!source.check_native_relations(&bad[0][0])?);
        let false_proof = program.prove(&bad)?;
        assert!(!program.verify(&false_proof));
        std::fs::write(
            artifact_directory.join(format!("{mode}-{count}-false-midpoint.proof")),
            &false_proof,
        )?;
        complete_forgery_rejections += 1;
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!program.verify(&trailing));
        reports.push(json!({"count":count,"mode":mode,"proof_bytes":proof.len(),
            "verified":true,"wrong_midpoint_proof_rejected":true,"trailing_rejected":true}));
    }
    std::fs::write(
        &args[1],
        serde_json::to_vec_pretty(
            &json!({"scope":"actual exported Keccak callable, public input/output receipts and one global committed-word transport; not EVM SHA3 or sponge padding",
            "primary_words_per_call":75,"source_trace_words_per_call":50,"midpoint_auxiliaries":25,
            "specialized_chiplets_per_call":1,"arithmetic_boolean_chiplets_per_call":0,
            "complete_proofs":reports.len(),"complete_forgery_rejections":complete_forgery_rejections,"proofs":reports}),
        )?,
    )?;
    Ok(())
}
