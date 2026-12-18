//! Bind direct TLOAD to explicit stack, context and KV histories and STOP.
//! The initial storage value is statement data, not authenticated Ethereum state.
use rcs::dsl::word::{
    self, Compiled,
    link::{self, Boundary},
};
use serde_json::json;
use std::collections::BTreeMap;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const TRANSACTION_SCOPE: u64 = 0x06543210;
const PERSISTENT_EPOCH: u64 = u64::MAX - 9;

fn inputs(source: &Compiled, values: &BTreeMap<String, u64>) -> Vec<u64> {
    source
        .source()
        .inputs
        .iter()
        .map(|input| {
            *values
                .get(&input.name)
                .unwrap_or_else(|| panic!("missing input {}", input.name))
        })
        .collect()
}
fn initial_inputs(is_static: bool) -> BTreeMap<String, u64> {
    let mut values = BTreeMap::new();
    for (name, value) in [
        ("run", 3),
        ("frame", 5),
        ("code", 7),
        ("clock", 10),
        ("pc", 1),
        ("hot", 200 | 1 << 32),
        ("code_size", 2),
        ("top_time", 0),
        ("code_time", 0),
        ("storage_owner_low", 17),
        ("storage_owner_middle", u64::MAX),
        (
            "storage_owner_scope_flags",
            0x87654321 | (u64::from(is_static) << 32) | (TRANSACTION_SCOPE << 33),
        ),
        ("storage_persistent_epoch", PERSISTENT_EPOCH),
        ("storage_context_time", 0),
        ("storage_value_time", 0),
    ] {
        values.insert(name.into(), value);
    }
    for (prefix, limbs) in [
        ("code_word", [0, 0, 0, 0x5c00000000000000]),
        ("stack_top", [u64::MAX, 1, 2, u64::MAX]),
        ("storage_value", [0xde, 0xad, 0xbe, 0xef]),
    ] {
        for (index, value) in limbs.into_iter().enumerate() {
            values.insert(format!("{prefix}_{index}"), value);
        }
    }
    values
}
fn cell(space: u64, owner: u64, index: u64, time: u64, value: [u64; 4]) -> Vec<u64> {
    let mut tuple = vec![1, space, owner, index, time];
    tuple.extend(value);
    tuple
}
fn kv(time: u64, value: [u64; 4]) -> Vec<u64> {
    let mut tuple = vec![
        1,
        12,
        17,
        u64::MAX,
        0x87654321,
        TRANSACTION_SCOPE,
        u64::MAX,
        1,
        2,
        u64::MAX,
        time,
    ];
    tuple.extend(value);
    tuple
}
fn rejected(
    program: &rcs::word_chiplets::protocol::WordProgram,
    frames: &[Vec<Vec<u64>>],
) -> Outcome<()> {
    if let Ok(proof) = program.prove(frames) {
        assert!(!program.verify(&proof));
    }
    Ok(())
}
fn native_boundaries(load: &Compiled) -> Outcome<usize> {
    let mut cases = 0;
    for gas in [0, 99, 100, 200, u32::MAX as u64] {
        for height in [0, 1, 2, 1024, 1025, 2047] {
            for is_static in [false, true] {
                let mut values = initial_inputs(is_static);
                values.insert("hot".into(), gas | height << 32);
                let run = load.evaluate(&inputs(load, &values))?;
                assert_eq!(run.admitted, gas >= 100 && (1..=1024).contains(&height));
                if run.admitted {
                    assert_eq!(run.outputs, vec![0xde, 0xad, 0xbe, 0xef]);
                }
                cases += 1;
            }
        }
    }
    for field in [
        "top_time",
        "code_time",
        "storage_context_time",
        "storage_value_time",
    ] {
        for time in [0, 9, 10, 11, u64::MAX] {
            let mut values = initial_inputs(false);
            values.insert(field.into(), time);
            assert_eq!(load.evaluate(&inputs(load, &values))?.admitted, time < 10);
            cases += 1;
        }
    }
    for flags in [0, 1u64 << 32, (1u64 << 33) - 1, 1u64 << 33, u64::MAX] {
        let mut values = initial_inputs(false);
        values.insert("storage_owner_scope_flags".into(), flags);
        assert_eq!(load.evaluate(&inputs(load, &values))?.admitted, true);
        cases += 1;
    }
    for (field, value) in [("clock", 0), ("clock", u64::MAX), ("pc", u64::MAX)] {
        let mut values = initial_inputs(false);
        values.insert(field.into(), value);
        assert!(!load.evaluate(&inputs(load, &values))?.admitted);
        cases += 1;
    }
    Ok(cases)
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("SOURCES_JSON OUTPUT_JSON".into());
    }
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(sources.len(), 2);
    let native_cases = native_boundaries(&sources[0])?;
    let mut proof_sizes = vec![];
    for is_static in [false, true] {
        let values = initial_inputs(is_static);
        let load = sources[0].generate(&inputs(&sources[0], &values))?;
        let mut stop_values = values.clone();
        stop_values.insert("clock".into(), 11);
        stop_values.insert("pc".into(), 2);
        stop_values.insert("hot".into(), 100 | 1 << 32);
        let stop = sources[1].generate(&inputs(&sources[1], &stop_values))?;
        let code = [0, 0, 0, 0x5c00000000000000];
        let context = [
            17,
            u64::MAX,
            0x87654321 | (u64::from(is_static) << 32) | (TRANSACTION_SCOPE << 33),
            PERSISTENT_EPOCH,
        ];
        let key = [u64::MAX, 1, 2, u64::MAX];
        let value = [0xde, 0xad, 0xbe, 0xef];
        let mut boundary = Boundary::default();
        boundary.resources.sends = vec![
            vec![2, 0x5c, 3, 10, 5, 7, 1, 200 | 1 << 32, 2],
            cell(3, 5, 0, 0, key),
            cell(5, 7, 0, 0, code),
            cell(4, 5, 0x102, 0, context),
            kv(0, value),
        ];
        boundary.resources.receives = vec![
            vec![16, 3, 5, 11, 0, 100, 0, 0, 0],
            cell(3, 5, 0, 10, value),
            cell(5, 7, 0, 10, code),
            cell(4, 5, 0x102, 10, context),
            kv(10, value),
        ];
        let program = link::program(&sources, &[1, 1], &boundary)?;
        let frames = vec![vec![load.frame], vec![stop.frame]];
        let proof = program.prove(&frames)?;
        assert!(program.verify(&proof));
        proof_sizes.push(proof.len());
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!program.verify(&trailing));
        for field in [
            "storage_value_0",
            "storage_persistent_epoch",
            "storage_owner_low",
            "storage_owner_scope_flags",
        ] {
            let mut forged_values = values.clone();
            *forged_values.get_mut(field).unwrap() ^= if field == "storage_owner_scope_flags" {
                1 << 33
            } else {
                1
            };
            let forged = sources[0].generate(&inputs(&sources[0], &forged_values))?;
            assert!(sources[0].check_native_relations(&forged.frame)?);
            let mut forged_frames = frames.clone();
            forged_frames[0][0] = forged.frame;
            rejected(&program, &forged_frames)?;
        }
    }
    let report = json!({"scope":"direct TLOAD/STOP linked histories; external initial KV/context; no Ethereum state authentication or complete transaction execution",
        "native_boundary_cases":native_cases,"complete_linked_proofs_accepted":2,"proof_bytes":proof_sizes,
        "locally_valid_forged_histories_rejected":8,"trailing_proofs_rejected":2,
        "layouts":sources.iter().map(|source|json!({"name":source.source().name,
            "primary_words":source.witness_words(),"chiplet_invocations":source.chiplets().len(),
            "sends":source.sends().len(),"receives":source.receives().len()})).collect::<Vec<_>>()});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
