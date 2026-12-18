//! Exact pricing and real SSTORE/STOP fragments with pricing call receipts.
//! Initial state/context/journal endpoints remain explicit statement data.
use rcs::dsl::word::{
    self, Compiled,
    link::{self, Boundary},
};
use serde_json::json;
use std::collections::BTreeMap;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const TRANSACTION_SCOPE: u64 = 0x06543210;
const PERSISTENT_EPOCH: u64 = u64::MAX - 9;
type Word = [u64; 4];
type Inputs = BTreeMap<String, u64>;
const KEY: Word = [5, 6, 7, 8];
const CONTEXT: Word = [17, 18, 19 | TRANSACTION_SCOPE << 33, PERSISTENT_EPOCH];
const CODE: Word = [0, 0, 0, 0x5500000000000000];
fn put(values: &mut Inputs, name: &str, value: u64) {
    values.insert(name.into(), value);
}
fn limbs(values: &mut Inputs, name: &str, words: Word) {
    for (i, value) in words.into_iter().enumerate() {
        put(values, &format!("{name}_{i}"), value);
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
fn quote(original: Word, current: Word, next: Word, warm: bool) -> (u64, i64) {
    let same = current == next;
    let clean = original == current;
    let original_zero = original == [0; 4];
    let charge = if same || !clean {
        100
    } else if original_zero {
        20000
    } else {
        2900
    };
    let refund = if same {
        0
    } else if clean {
        if !original_zero && next == [0; 4] {
            4800
        } else {
            0
        }
    } else {
        (if !original_zero && current == [0; 4] {
            -4800
        } else {
            0
        }) + (if !original_zero && next == [0; 4] {
            4800
        } else {
            0
        }) + (if original == next {
            if original_zero { 19900 } else { 2800 }
        } else {
            0
        })
    };
    (charge + if warm { 0 } else { 2100 }, refund)
}
fn pricing_inputs(original: Word, current: Word, next: Word, warm: bool) -> Vec<u64> {
    original
        .into_iter()
        .chain(current)
        .chain(next)
        .chain([u64::from(warm)])
        .collect()
}
fn base(
    original: Word,
    current: Word,
    next: Word,
    cold: bool,
    gas: u64,
    height: u64,
    refund: i64,
) -> Inputs {
    let (price, delta) = quote(original, current, next, !cold);
    let mut values = Inputs::new();
    for (name, value) in [
        ("run", 3),
        ("frame", 5),
        ("code", 7),
        ("clock", 10),
        ("pc", 1),
        ("hot", gas | height << 32),
        ("code_size", 2),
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
        ("storage_original_time", 0),
        ("storage_refund", refund as u64),
        ("storage_refund_time", 0),
        ("storage_charge", price),
        ("storage_refund_delta", delta as u64),
        ("journal_top", 0),
        ("journal_frontier", 0),
        ("journal_warm_time", 0),
        ("journal_store_time", 0),
    ] {
        put(&mut values, name, value);
    }
    for (name, value) in [
        ("code_word", CODE),
        ("stack_top", KEY),
        ("stack_lower", next),
        ("storage_current", current),
        ("storage_original", original),
    ] {
        limbs(&mut values, name, value);
    }
    values
}
fn cell(kind: u64, owner: u64, index: u64, time: u64, value: Word) -> Vec<u64> {
    let mut t = vec![1, kind, owner, index, time];
    t.extend(value);
    t
}
fn kv(kind: u64, time: u64, value: Word) -> Vec<u64> {
    let mut t = vec![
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
    t.extend(KEY);
    t.push(time);
    t.extend(value);
    t
}
fn control(clock: u64, pc: u64, gas: u64, height: u64) -> Vec<u64> {
    vec![2, 0x55, 3, clock, 5, 7, pc, gas | height << 32, 2]
}
fn prove(
    sources: &[Compiled],
    counts: &[u32],
    frames: &[Vec<Vec<u64>>],
    boundary: &Boundary,
) -> Outcome<usize> {
    let program = link::program(sources, counts, boundary)?;
    let proof = program.prove(frames)?;
    assert!(program.verify(&proof));
    let mut trailing = proof.clone();
    trailing.push(0);
    assert!(!program.verify(&trailing));
    Ok(proof.len())
}
fn reject(
    sources: &[Compiled],
    counts: &[u32],
    frames: &[Vec<Vec<u64>>],
    boundary: &Boundary,
) -> Outcome<()> {
    let program = link::program(sources, counts, boundary)?;
    if let Ok(proof) = program.prove(frames) {
        assert!(!program.verify(&proof));
    }
    Ok(())
}
fn pricing(helper: &Compiled) -> Outcome<serde_json::Value> {
    let words = [[0; 4], [1, 2, 3, 4], [4, 3, 2, 1], [1 << 63, 1 << 63, 0, 0]];
    let mut frames = vec![];
    let mut boundary = Boundary::default();
    let mut count = 0;
    for original in words {
        for current in words {
            for next in words {
                for warm in [false, true] {
                    let arguments = pricing_inputs(original, current, next, warm);
                    let run = helper.generate(&arguments)?;
                    let (charge, delta) = quote(original, current, next, warm);
                    let results = vec![charge, delta as u64, u64::from(current == next)];
                    assert_eq!(run.outputs, results);
                    boundary.calls.push(link::PublicCall {
                        callee: "sstore_pricing".into(),
                        arguments,
                        results,
                    });
                    frames.push(run.frame);
                    count += 1;
                }
            }
        }
    }
    let sources = vec![helper.clone()];
    let frames = vec![frames];
    let bytes = prove(&sources, &[count], &frames, &boundary)?;
    boundary.calls[0].results[0] ^= 1;
    reject(&sources, &[count], &frames, &boundary)?;
    Ok(
        json!({"reference_cases":count,"complete_proof_bytes":bytes,"wrong_result_receipt_rejected":1}),
    )
}
fn native_guards(
    source: &Compiled,
    original: Word,
    current: Word,
    next: Word,
    cold: bool,
) -> Outcome<usize> {
    let (price, _) = quote(original, current, next, !cold);
    let mut count = 0;
    for gas in [0, 100, 2300, 2301, price - 1, price, u32::MAX as u64] {
        for height in [0, 1, 2, 1024, 1025, 2047] {
            for is_static in [false, true] {
                for extent in [0, 1, (1 << 21) - 1] {
                    let mut values = base(original, current, next, cold, gas, height, 0);
                    put(&mut values, "hot", gas | height << 32 | extent << 43);
                    put(
                        &mut values,
                        "storage_owner_scope_flags",
                        19 | u64::from(is_static) << 32 | TRANSACTION_SCOPE << 33,
                    );
                    assert_eq!(
                        source.evaluate(&input(source, &values))?.admitted,
                        gas > 2300 && gas >= price && (2..=1024).contains(&height) && !is_static
                    );
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}
struct Fragment {
    sources: Vec<Compiled>,
    counts: Vec<u32>,
    frames: Vec<Vec<Vec<u64>>>,
    boundary: Boundary,
    values: Inputs,
}
fn fixture(
    opcode: &Compiled,
    helper: &Compiled,
    stop: &Compiled,
    original: Word,
    current: Word,
    next: Word,
    cold: bool,
    changed: bool,
) -> Outcome<Fragment> {
    let gas = 30000;
    let old_refund = 5000;
    let (price, delta) = quote(original, current, next, !cold);
    let values = base(original, current, next, cold, gas, 2, old_refund);
    let caller = opcode.generate(&input(opcode, &values))?;
    let helper_frames = if changed {
        vec![
            helper
                .generate(&pricing_inputs(original, current, next, !cold))?
                .frame,
        ]
    } else {
        vec![]
    };
    let mut stop_values = values.clone();
    put(&mut stop_values, "clock", 11);
    put(&mut stop_values, "pc", 2);
    put(&mut stop_values, "hot", gas - price);
    let stop_run = stop.generate(&input(stop, &stop_values))?;
    let mut boundary = Boundary::default();
    boundary.resources.sends = vec![
        control(10, 1, gas, 2),
        cell(3, 5, 1, 0, KEY),
        cell(3, 5, 0, 0, next),
        cell(5, 7, 0, 0, CODE),
        cell(4, 5, 0x102, 0, CONTEXT),
        kv(11, 0, current),
        kv(13, 0, [u64::from(!cold), 0, 0, 0]),
    ];
    boundary.resources.receives = vec![
        vec![16, 3, 5, 11, 0, gas - price, 0, 0, 0],
        cell(3, 5, 1, 10, KEY),
        cell(3, 5, 0, 10, next),
        cell(5, 7, 0, 10, CODE),
        cell(4, 5, 0x102, 10, CONTEXT),
        kv(11, 10, next),
        kv(13, 10, [1, 0, 0, 0]),
    ];
    if changed {
        boundary.resources.sends.extend([
            kv(15, 0, original),
            cell(4, 5, 0x103, 0, [old_refund as u64, 0, 0, 0]),
        ]);
        boundary.resources.receives.extend([
            kv(15, 10, original),
            cell(4, 5, 0x103, 10, [(old_refund + delta) as u64, 0, 0, 0]),
        ]);
    }
    if cold || changed {
        boundary.resources.sends.push(vec![21, 3, 0, 0]);
        boundary
            .resources
            .receives
            .push(vec![21, 3, 10, u64::from(cold) + u64::from(changed)]);
        let mut entries = vec![];
        if cold {
            entries.push((13, [0; 4]));
        }
        if changed {
            entries.push((11, current));
        }
        for (index, (kind, previous)) in entries.into_iter().enumerate() {
            for space in [8, 9, 10] {
                boundary
                    .resources
                    .sends
                    .push(cell(space, 3, index as u64, 0, [0; 4]));
            }
            for (space, value) in [
                (
                    8,
                    [
                        17,
                        18,
                        19 | kind << 32,
                        if kind == 11 {
                            PERSISTENT_EPOCH
                        } else {
                            TRANSACTION_SCOPE
                        },
                    ],
                ),
                (9, KEY),
                (10, previous),
            ] {
                boundary
                    .resources
                    .receives
                    .push(cell(space, 3, index as u64, 10, value));
            }
        }
    }
    Ok(Fragment {
        sources: vec![opcode.clone(), helper.clone(), stop.clone()],
        counts: vec![1, u32::from(changed), 1],
        frames: vec![vec![caller.frame], helper_frames, vec![stop_run.frame]],
        boundary,
        values,
    })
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
    let helper = find("helper_SSTORE_0x55_pricing");
    let stop = find("opcode_STOP_0x00_variant_1");
    let pricing = pricing(&helper)?;
    let mut fragments = vec![];
    let mut guards = 0;
    let mut rejected = 1;
    for (cold, changed, original, current, next) in [
        (false, false, [7; 4], [1; 4], [1; 4]),
        (true, false, [7; 4], [1; 4], [1; 4]),
        (false, true, [0; 4], [0; 4], [1; 4]),
        (true, true, [7; 4], [7; 4], [0; 4]),
        (false, true, [7; 4], [0; 4], [7; 4]),
    ] {
        let name = format!(
            "opcode_SSTORE_0x55_{}_{}",
            if cold { "cold" } else { "warm" },
            if changed { "changed" } else { "unchanged" }
        );
        let opcode = find(&name);
        guards += native_guards(&opcode, original, current, next, cold)?;
        let fragment = fixture(
            &opcode, &helper, &stop, original, current, next, cold, changed,
        )?;
        let bytes = prove(
            &fragment.sources,
            &fragment.counts,
            &fragment.frames,
            &fragment.boundary,
        )?;
        if !changed {
            let mut bad = fragment.boundary.clone();
            let endpoint = bad
                .resources
                .sends
                .iter_mut()
                .find(|tuple| tuple.len() == 15 && tuple[1] == 11)
                .unwrap();
            endpoint[11] ^= 1;
            reject(&fragment.sources, &fragment.counts, &fragment.frames, &bad)?;
            rejected += 1;
        } else {
            // Even a statement with a correspondingly altered halt gas cannot
            // rescue a locally valid caller using the wrong helper charge.
            let mut values = fragment.values.clone();
            let wrong_price = if quote(original, current, next, !cold).0 == 100 {
                101
            } else {
                100
            };
            put(&mut values, "storage_charge", wrong_price);
            let caller = opcode.generate(&input(&opcode, &values))?;
            let mut stop_values = values.clone();
            put(&mut stop_values, "clock", 11);
            put(&mut stop_values, "pc", 2);
            put(&mut stop_values, "hot", 30000 - wrong_price);
            let stop_run = stop.generate(&input(&stop, &stop_values))?;
            let mut frames = fragment.frames.clone();
            frames[0][0] = caller.frame;
            frames[2][0] = stop_run.frame;
            let mut boundary = fragment.boundary.clone();
            boundary.resources.receives[0][5] = 30000 - wrong_price;
            reject(&fragment.sources, &fragment.counts, &frames, &boundary)?;
            rejected += 1;
        }
        fragments.push(json!({"name":name,"proof_bytes":bytes}));
    }
    let report = json!({"scope":"exact SSTORE pricing and four successful conformations with explicit state/context/journal boundaries; no authenticated state root or fault completeness",
        "pricing":pricing,"native_guard_cases":guards,"complete_fragment_proofs":5,"malformed_linked_cases_rejected":rejected,
        "fragments":fragments,"layouts":all.iter().map(|source|json!({"name":source.source().name,"primary_words":source.witness_words(),"arithmetic_image_words":source.images().unwrap().matrix.rows.len()})).collect::<Vec<_>>()});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
