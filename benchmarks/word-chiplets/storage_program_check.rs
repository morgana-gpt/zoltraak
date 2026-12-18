//! Connected transient writes/reads and cold-to-warm persistent reads.
//! KV/context/journal initialization is explicit statement data in this fixture.
use rcs::dsl::word::{
    self, Compiled, Execution,
    link::{self, Boundary},
};
use serde_json::json;
use std::collections::BTreeMap;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const TRANSACTION_SCOPE: u64 = 0x06543210;
const PERSISTENT_EPOCH: u64 = u64::MAX - 9;
type Inputs = BTreeMap<String, u64>;
fn put(values: &mut Inputs, name: &str, value: u64) {
    values.insert(name.into(), value);
}
fn limbs(values: &mut Inputs, prefix: &str, words: [u64; 4]) {
    for (i, value) in words.into_iter().enumerate() {
        put(values, &format!("{prefix}_{i}"), value);
    }
}
fn input(source: &Compiled, values: &Inputs) -> Vec<u64> {
    source
        .source()
        .inputs
        .iter()
        .map(|named| {
            *values
                .get(&named.name)
                .unwrap_or_else(|| panic!("missing {}", named.name))
        })
        .collect()
}
fn base(code: [u64; 4], clock: u64, pc: u64, gas: u64, height: u64) -> Inputs {
    let mut values = Inputs::new();
    for (name, value) in [
        ("run", 3),
        ("frame", 5),
        ("code", 7),
        ("clock", clock),
        ("pc", pc),
        ("hot", gas | height << 32),
        ("code_size", 3),
        ("top_time", 0),
        ("lower_time", 0),
        ("code_time", 0),
        ("storage_owner_low", 17),
        ("storage_owner_middle", 18),
        ("storage_owner_scope_flags", 19 | TRANSACTION_SCOPE << 33),
        ("storage_persistent_epoch", PERSISTENT_EPOCH),
        ("storage_context_time", 0),
        ("storage_value_time", 0),
        ("storage_warm_time", 0),
        ("journal_top", 0),
        ("journal_frontier", 0),
        ("journal_time", 0),
    ] {
        put(&mut values, name, value);
    }
    limbs(&mut values, "code_word", code);
    values
}
fn cell(kind: u64, owner: u64, index: u64, time: u64, value: [u64; 4]) -> Vec<u64> {
    let mut tuple = vec![1, kind, owner, index, time];
    tuple.extend(value);
    tuple
}
fn kv(kind: u64, key: [u64; 4], time: u64, value: [u64; 4]) -> Vec<u64> {
    let mut tuple = vec![
        1,
        kind,
        17,
        18,
        19,
        if kind == 11 {
            PERSISTENT_EPOCH
        } else {
            TRANSACTION_SCOPE
        },
    ];
    tuple.extend(key);
    tuple.push(time);
    tuple.extend(value);
    tuple
}
fn header(kind: u64) -> [u64; 4] {
    [
        17,
        18,
        19 | kind << 32,
        if kind == 11 {
            PERSISTENT_EPOCH
        } else {
            TRANSACTION_SCOPE
        },
    ]
}
fn control(opcode: u64, clock: u64, pc: u64, gas: u64, height: u64) -> Vec<u64> {
    vec![2, opcode, 3, clock, 5, 7, pc, gas | height << 32, 3]
}
fn halt(clock: u64, gas: u64) -> Vec<u64> {
    vec![16, 3, 5, clock, 0, gas, 0, 0, 0]
}
fn prove(sources: &[Compiled], runs: &[Execution], boundary: &Boundary) -> Outcome<usize> {
    let counts = vec![1; sources.len()];
    let program = link::program(sources, &counts, boundary)?;
    let frames = runs
        .iter()
        .map(|run| vec![run.frame.clone()])
        .collect::<Vec<_>>();
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    let mut trailing = proof.clone();
    trailing.push(0);
    assert!(!program.verify(&trailing));
    Ok(proof.len())
}
fn reject(sources: &[Compiled], runs: &[Execution], boundary: &Boundary) -> Outcome<()> {
    let program = link::program(sources, &vec![1; sources.len()], boundary)?;
    let frames = runs
        .iter()
        .map(|run| vec![run.frame.clone()])
        .collect::<Vec<_>>();
    if let Ok(proof) = program.prove(&frames) {
        assert!(!program.verify(&proof));
    }
    Ok(())
}
fn native_store(store: &Compiled) -> Outcome<usize> {
    let mut cases = 0;
    for gas in [0, 99, 100, 500, u32::MAX as u64] {
        for height in [0, 1, 2, 3, 1024, 1025, 2047] {
            for (is_static, paid_extent) in [
                (false, 0),
                (true, 0),
                (false, 1),
                (true, 1),
                (false, (1u64 << 21) - 1),
                (true, (1u64 << 21) - 1),
            ] {
                let mut values = base([0; 4], 10, 1, gas, height);
                put(&mut values, "hot", gas | height << 32 | paid_extent << 43);
                put(
                    &mut values,
                    "storage_owner_scope_flags",
                    19 | u64::from(is_static) << 32 | TRANSACTION_SCOPE << 33,
                );
                limbs(&mut values, "stack_top", [1; 4]);
                limbs(&mut values, "stack_lower", [2; 4]);
                limbs(&mut values, "storage_previous", [3; 4]);
                assert_eq!(
                    store.evaluate(&input(store, &values))?.admitted,
                    gas >= 100 && (2..=1024).contains(&height) && !is_static
                );
                cases += 1;
            }
        }
    }
    Ok(cases)
}
fn transient(sources: &[Compiled]) -> Outcome<serde_json::Value> {
    let code = [0, 0, 0, 0x5d5c000000000000];
    let key = [u64::MAX, 2, 3, 4];
    let new = [0xde, 0xad, 0xbe, 0xef];
    let previous = [7, 8, 9, 10];
    let context = [17, 18, 19 | TRANSACTION_SCOPE << 33, PERSISTENT_EPOCH];
    let mut store_values = base(code, 10, 1, 500, 3);
    limbs(&mut store_values, "stack_top", key);
    limbs(&mut store_values, "stack_lower", new);
    limbs(&mut store_values, "storage_previous", previous);
    let store = sources[0].generate(&input(&sources[0], &store_values))?;
    let mut load_values = base(code, 11, 2, 400, 1);
    for name in ["code_time", "storage_context_time", "storage_value_time"] {
        put(&mut load_values, name, 10);
    }
    limbs(&mut load_values, "stack_top", key);
    limbs(&mut load_values, "storage_value", new);
    let load = sources[1].generate(&input(&sources[1], &load_values))?;
    assert_eq!(load.outputs, new);
    let stop_values = base(code, 12, 3, 300, 1);
    let stop = sources[2].generate(&input(&sources[2], &stop_values))?;
    let mut boundary = Boundary::default();
    boundary.resources.sends = vec![
        control(0x5d, 10, 1, 500, 3),
        cell(3, 5, 0, 0, key),
        cell(3, 5, 1, 0, new),
        cell(3, 5, 2, 0, key),
        cell(5, 7, 0, 0, code),
        cell(4, 5, 0x102, 0, context),
        kv(12, key, 0, previous),
        vec![21, 3, 0, 0],
        cell(8, 3, 0, 0, [0; 4]),
        cell(9, 3, 0, 0, [0; 4]),
        cell(10, 3, 0, 0, [0; 4]),
    ];
    boundary.resources.receives = vec![
        halt(12, 300),
        cell(3, 5, 0, 11, new),
        cell(3, 5, 1, 10, new),
        cell(3, 5, 2, 10, key),
        cell(5, 7, 0, 11, code),
        cell(4, 5, 0x102, 11, context),
        kv(12, key, 11, new),
        vec![21, 3, 10, 1],
        cell(8, 3, 0, 10, header(12)),
        cell(9, 3, 0, 10, key),
        cell(10, 3, 0, 10, previous),
    ];
    let runs = vec![store, load, stop];
    let bytes = prove(sources, &runs, &boundary)?;
    for field in ["storage_previous_0", "journal_time", "journal_frontier"] {
        let mut changed = store_values.clone();
        *changed.get_mut(field).unwrap() ^= 1;
        let forged = sources[0].generate(&input(&sources[0], &changed))?;
        assert!(sources[0].check_native_relations(&forged.frame)?);
        let mut altered = runs.clone();
        altered[0] = forged;
        reject(sources, &altered, &boundary)?;
    }
    Ok(
        json!({"proof_bytes":bytes,"initial_gas":500,"final_gas":300,
        "initial_stack_height":3,"final_stack_height":1,"journal_records_appended":1,
        "locally_valid_forged_histories_rejected":3}),
    )
}
fn persistent(sources: &[Compiled]) -> Outcome<serde_json::Value> {
    let code = [0, 0, 0, 0x5454000000000000];
    let key = [u64::MAX, 2, 3, 4];
    let context = [17, 18, 19 | TRANSACTION_SCOPE << 33, PERSISTENT_EPOCH];
    let mut cold_values = base(code, 10, 1, 3000, 1);
    limbs(&mut cold_values, "stack_top", key);
    limbs(&mut cold_values, "storage_value", key);
    let cold = sources[0].generate(&input(&sources[0], &cold_values))?;
    let mut warm_values = base(code, 11, 2, 900, 1);
    for name in [
        "code_time",
        "top_time",
        "storage_context_time",
        "storage_value_time",
        "storage_warm_time",
    ] {
        put(&mut warm_values, name, 10);
    }
    limbs(&mut warm_values, "stack_top", key);
    limbs(&mut warm_values, "storage_value", key);
    let warm = sources[1].generate(&input(&sources[1], &warm_values))?;
    let stop_values = base(code, 12, 3, 800, 1);
    let stop = sources[2].generate(&input(&sources[2], &stop_values))?;
    let mut boundary = Boundary::default();
    boundary.resources.sends = vec![
        control(0x54, 10, 1, 3000, 1),
        cell(3, 5, 0, 0, key),
        cell(5, 7, 0, 0, code),
        cell(4, 5, 0x102, 0, context),
        kv(11, key, 0, key),
        kv(13, key, 0, [0; 4]),
        vec![21, 3, 0, 0],
        cell(8, 3, 0, 0, [0; 4]),
        cell(9, 3, 0, 0, [0; 4]),
        cell(10, 3, 0, 0, [0; 4]),
    ];
    boundary.resources.receives = vec![
        halt(12, 800),
        cell(3, 5, 0, 11, key),
        cell(5, 7, 0, 11, code),
        cell(4, 5, 0x102, 11, context),
        kv(11, key, 11, key),
        kv(13, key, 11, [1, 0, 0, 0]),
        vec![21, 3, 10, 1],
        cell(8, 3, 0, 10, header(13)),
        cell(9, 3, 0, 10, key),
        cell(10, 3, 0, 10, [0; 4]),
    ];
    let runs = vec![cold, warm, stop];
    let bytes = prove(sources, &runs, &boundary)?;
    let mut changed = cold_values.clone();
    put(&mut changed, "journal_top", 1);
    let forged = sources[0].generate(&input(&sources[0], &changed))?;
    let mut altered = runs.clone();
    altered[0] = forged;
    reject(sources, &altered, &boundary)?;
    // The warm local circuit has no guessed warmth flag. Its literal-one
    // endpoint prevents selecting the cheaper conformation on a cold key.
    let mut underpriced = base([0, 0, 0, 0x5400000000000000], 10, 1, 3000, 1);
    limbs(&mut underpriced, "stack_top", key);
    limbs(&mut underpriced, "storage_value", key);
    let wrong = sources[1].generate(&input(&sources[1], &underpriced))?;
    let wrong_stop = sources[2].generate(&input(&sources[2], &base([0; 4], 11, 2, 2900, 1)))?;
    let short_sources = vec![sources[1].clone(), sources[2].clone()];
    let mut wrong_boundary = Boundary::default();
    wrong_boundary.resources.sends = vec![
        control(0x54, 10, 1, 3000, 1),
        cell(3, 5, 0, 0, key),
        cell(5, 7, 0, 0, [0, 0, 0, 0x5400000000000000]),
        cell(4, 5, 0x102, 0, context),
        kv(11, key, 0, key),
        kv(13, key, 0, [0; 4]),
    ];
    wrong_boundary.resources.receives = vec![
        halt(11, 2900),
        cell(3, 5, 0, 10, key),
        cell(5, 7, 0, 10, [0, 0, 0, 0x5400000000000000]),
        cell(4, 5, 0x102, 10, context),
        kv(11, key, 10, key),
        kv(13, key, 10, [1, 0, 0, 0]),
    ];
    reject(&short_sources, &[wrong, wrong_stop], &wrong_boundary)?;
    Ok(
        json!({"proof_bytes":bytes,"initial_gas":3000,"final_gas":800,"cold_charge":2100,"warm_charge":100,
        "journal_records_appended":1,"wrong_journal_head_rejected":1,"underpriced_warm_on_cold_rejected":1}),
    )
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("SOURCES_JSON OUTPUT_JSON".into());
    }
    let all = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let find = |name: &str| {
        all.iter()
            .find(|source| source.source().name == name)
            .unwrap()
            .clone()
    };
    let store = find("opcode_TSTORE_0x5D_variant_1");
    let native_cases = native_store(&store)?;
    let transient = transient(&[
        store,
        find("opcode_TLOAD_0x5C_variant_1"),
        find("opcode_STOP_0x00_variant_1"),
    ])?;
    let persistent = persistent(&[
        find("opcode_SLOAD_0x54_cold"),
        find("opcode_SLOAD_0x54_warm"),
        find("opcode_STOP_0x00_variant_1"),
    ])?;
    let report = json!({"scope":"connected storage/journal fragments with explicit external initialization; no state-root or transaction validation",
        "native_store_cases":native_cases,"complete_linked_proofs_accepted":2,"transient":transient,"persistent":persistent,
        "layouts":all.iter().map(|source|json!({"name":source.source().name,"primary_words":source.witness_words(),
            "arithmetic_image_words":source.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>()});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
