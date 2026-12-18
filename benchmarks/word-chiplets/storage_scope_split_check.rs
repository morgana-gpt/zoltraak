use rcs::dsl::word::{
    self, Compiled, Execution,
    link::{self, Boundary},
};
use serde_json::json;
use std::collections::BTreeMap;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Word = [u64; 4];
type Inputs = BTreeMap<String, u64>;
const SCOPE: u64 = (1 << 31) - 1;
const OLD_EPOCH: u64 = u64::MAX - 1;
const NEW_EPOCH: u64 = u64::MAX;
const KEY: Word = [u64::MAX, 6, 7, u64::MAX];
const TRANSIENT_KEY: Word = [9, 10, 11, 12];
fn put(m: &mut Inputs, name: &str, value: u64) {
    m.insert(name.into(), value);
}
fn limbs(m: &mut Inputs, prefix: &str, words: Word) {
    for (i, v) in words.into_iter().enumerate() {
        put(m, &format!("{prefix}_{i}"), v)
    }
}
fn input(c: &Compiled, m: &Inputs) -> Vec<u64> {
    c.source()
        .inputs
        .iter()
        .map(|v| {
            *m.get(&v.name)
                .unwrap_or_else(|| panic!("{} missing {}", c.source().name, v.name))
        })
        .collect()
}
fn evaluate(c: &Compiled, m: &Inputs) -> rcs::Result<Execution> {
    c.evaluate(&input(c, m))
}
fn base(opcode: u64, frame: u64, clock: u64, scope: u64, epoch: u64, is_static: bool) -> Inputs {
    let mut m = Inputs::from_iter(
        [
            ("run", 3),
            ("frame", frame),
            ("code", 100 + frame),
            ("clock", clock),
            ("pc", 1),
            ("hot", 100000 | (2 << 32)),
            ("code_size", 2),
            ("top_time", 0),
            ("lower_time", 0),
            ("code_time", 0),
            ("storage_owner_low", 17),
            ("storage_owner_middle", 18),
            (
                "storage_owner_scope_flags",
                19 | (u64::from(is_static) << 32) | (scope << 33),
            ),
            ("storage_persistent_epoch", epoch),
            ("storage_context_time", 0),
            ("storage_value_time", 0),
            ("storage_warm_time", 0),
            ("storage_original_time", 0),
            ("storage_refund", 0),
            ("storage_refund_time", 0),
            ("storage_charge", 0),
            ("storage_refund_delta", 0),
            ("journal_top", 0),
            ("journal_frontier", 0),
            ("journal_time", 0),
            ("journal_warm_time", 0),
            ("journal_store_time", 0),
        ]
        .map(|(k, v)| (k.into(), v)),
    );
    for (prefix, words) in [
        ("code_word", [0, 0, 0, opcode << 56]),
        ("stack_top", KEY),
        ("stack_lower", [8; 4]),
        ("storage_value", [7; 4]),
        ("storage_previous", [0; 4]),
        ("storage_current", [7; 4]),
        ("storage_original", [7; 4]),
    ] {
        limbs(&mut m, prefix, words)
    }
    m
}
fn find(all: &[Compiled], name: &str) -> usize {
    all.iter().position(|c| c.source().name == name).unwrap()
}
fn append(
    all: &[Compiled],
    frames: &mut [Vec<Vec<u64>>],
    runs: &mut Vec<Execution>,
    name: &str,
    m: &Inputs,
) -> Outcome<Execution> {
    let i = find(all, name);
    let e = evaluate(&all[i], m)?;
    assert!(e.admitted, "{name}: {m:?}");
    frames[i].push(e.frame.clone());
    runs.push(e.clone());
    Ok(e)
}
fn public_boundary(runs: &[Execution]) -> Boundary {
    let mut net = BTreeMap::<Vec<u64>, i32>::new();
    for e in runs {
        for t in &e.receives {
            *net.entry(t.clone()).or_default() -= 1
        }
        for t in &e.sends {
            *net.entry(t.clone()).or_default() += 1
        }
    }
    let mut b = Boundary::default();
    for (t, n) in net {
        for _ in 0..n.unsigned_abs() {
            if n < 0 {
                b.resources.sends.push(t.clone())
            } else {
                b.resources.receives.push(t.clone())
            }
        }
    }
    b
}
fn rejection(all: &[Compiled], frames: &[Vec<Vec<u64>>], boundary: &Boundary) -> Outcome<()> {
    let p = link::program(
        all,
        &frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>(),
        boundary,
    )?;
    if let Ok(q) = p.prove(frames) {
        assert!(!p.verify(&q))
    }
    Ok(())
}
fn native_decode(all: &[Compiled], admission: &Compiled) -> Outcome<(usize, usize)> {
    let mut accepted = 0;
    let mut rejected = 0;
    for scope in [0, 1, 0x06543210, SCOPE] {
        for epoch in [0, 1, u64::MAX - 9, u64::MAX] {
            for is_static in [false, true] {
                for high in [0, 19, u32::MAX as u64] {
                    let a =
                        admission.evaluate(&[17, 18, high, u64::from(is_static), scope, epoch])?;
                    assert!(a.admitted);
                    assert_eq!(
                        a.outputs,
                        [
                            17,
                            18,
                            high | (u64::from(is_static) << 32) | (scope << 33),
                            epoch
                        ]
                    );
                    accepted += 1;
                    for (name, kind) in [
                        ("opcode_TLOAD_0x5C_variant_1", 12),
                        ("opcode_SLOAD_0x54_warm", 11),
                    ] {
                        let mut m = base(
                            if kind == 12 { 0x5c } else { 0x54 },
                            5,
                            10,
                            scope,
                            epoch,
                            is_static,
                        );
                        put(
                            &mut m,
                            "storage_owner_scope_flags",
                            high | (u64::from(is_static) << 32) | (scope << 33),
                        );
                        let c = &all[find(all, name)];
                        let e = evaluate(c, &m)?;
                        assert!(e.admitted);
                        let target = e
                            .receives
                            .iter()
                            .find(|t| t[0] == 1 && t[1] == kind && t.len() == 15)
                            .unwrap();
                        assert_eq!(
                            &target[2..6],
                            &[17, 18, high, if kind == 11 { epoch } else { scope }]
                        );
                        let warm = e.receives.iter().find(|t| t[0] == 1 && t[1] == 13);
                        if let Some(w) = warm {
                            assert_eq!(w[5], scope)
                        }
                        accepted += 1;
                    }
                }
            }
        }
    }
    for values in [
        [17, 18, 19, 0, 1 << 31, u64::MAX],
        [17, 18, 19, 2, 1, u64::MAX],
        [17, 18, 1 << 32, 0, 1, u64::MAX],
    ] {
        assert!(!admission.evaluate(&values)?.admitted);
        rejected += 1
    }
    Ok((accepted, rejected))
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(args.len(), 3);
    let all = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    assert_eq!(all.len(), 14);
    let admission = word::compile_library(&std::fs::read_to_string(&args[1])?, &BTreeMap::new())?;
    let (accepted, rejected) = native_decode(&all, &admission[0])?;
    let mut frames = vec![vec![]; all.len()];
    let mut runs = vec![];
    for (frame, clock, epoch, cold, current, next, top, frontier, warm_time, original_time) in [
        (5, 10, OLD_EPOCH, true, [7; 4], [8; 4], 0, 0, 0, 0),
        (6, 20, NEW_EPOCH, false, [0; 4], [9; 4], 2, 10, 10, 10),
    ] {
        let mut m = base(0x55, frame, clock, SCOPE, epoch, false);
        limbs(&mut m, "storage_current", current);
        limbs(&mut m, "stack_lower", next);
        for (n, v) in [
            ("journal_top", top),
            ("journal_frontier", frontier),
            ("storage_warm_time", warm_time),
            ("storage_original_time", original_time),
        ] {
            put(&mut m, n, v)
        }
        let arguments = [
            vec![7; 4],
            current.to_vec(),
            next.to_vec(),
            vec![u64::from(!cold)],
        ]
        .concat();
        let helper = append(
            &all,
            &mut frames,
            &mut runs,
            "helper_SSTORE_0x55_pricing",
            &all[find(&all, "helper_SSTORE_0x55_pricing")]
                .source()
                .inputs
                .iter()
                .zip(&arguments)
                .map(|(w, &v)| (w.name.clone(), v))
                .collect(),
        )?;
        assert_eq!(helper.outputs[0], if cold { 5000 } else { 100 });
        put(&mut m, "storage_charge", helper.outputs[0]);
        put(&mut m, "storage_refund_delta", helper.outputs[1]);
        let name = if cold {
            "opcode_SSTORE_0x55_cold_changed"
        } else {
            "opcode_SSTORE_0x55_warm_changed"
        };
        let e = append(&all, &mut frames, &mut runs, name, &m)?;
        for kind in [11, 13, 15] {
            let t = e
                .receives
                .iter()
                .find(|t| t[0] == 1 && t[1] == kind && t.len() == 15)
                .unwrap();
            assert_eq!(t[5], if kind == 11 { epoch } else { SCOPE });
            if kind == 15 {
                assert_eq!(&t[11..], [7; 4])
            }
        }
        let mut stop = m.clone();
        put(&mut stop, "clock", clock + 1);
        put(&mut stop, "pc", 2);
        put(&mut stop, "hot", 100000 - helper.outputs[0]);
        append(
            &all,
            &mut frames,
            &mut runs,
            "opcode_STOP_0x00_variant_1",
            &stop,
        )?;
    }
    let mut store = base(0x5d, 7, 30, SCOPE, OLD_EPOCH, false);
    limbs(&mut store, "stack_top", TRANSIENT_KEY);
    limbs(&mut store, "stack_lower", [0xde, 0xad, 0xbe, 0xef]);
    put(&mut store, "journal_top", 3);
    put(&mut store, "journal_frontier", 20);
    let e = append(
        &all,
        &mut frames,
        &mut runs,
        "opcode_TSTORE_0x5D_variant_1",
        &store,
    )?;
    assert!(
        e.sends
            .iter()
            .any(|t| t.len() == 15 && t[1] == 12 && t[5] == SCOPE)
    );
    let mut stop = store.clone();
    put(&mut stop, "clock", 31);
    put(&mut stop, "pc", 2);
    put(&mut stop, "hot", 99900);
    append(
        &all,
        &mut frames,
        &mut runs,
        "opcode_STOP_0x00_variant_1",
        &stop,
    )?;
    let mut load = base(0x5c, 8, 40, SCOPE, NEW_EPOCH, true);
    limbs(&mut load, "stack_top", TRANSIENT_KEY);
    limbs(&mut load, "storage_value", [0xde, 0xad, 0xbe, 0xef]);
    put(&mut load, "storage_value_time", 30);
    let e = append(
        &all,
        &mut frames,
        &mut runs,
        "opcode_TLOAD_0x5C_variant_1",
        &load,
    )?;
    assert_eq!(e.outputs, [0xde, 0xad, 0xbe, 0xef]);
    let mut stop = load.clone();
    put(&mut stop, "clock", 41);
    put(&mut stop, "pc", 2);
    put(&mut stop, "hot", 99900 | (2 << 32));
    append(
        &all,
        &mut frames,
        &mut runs,
        "opcode_STOP_0x00_variant_1",
        &stop,
    )?;
    let head = Inputs::from_iter(
        [
            ("run", 3),
            ("initial_frontier", 0),
            ("final_frontier", 30),
            ("final_top", 4),
            ("capacity", 4),
            ("final_clock", 41),
        ]
        .map(|(k, v)| (k.into(), v)),
    );
    append(
        &all,
        &mut frames,
        &mut runs,
        "declare_journal_head_anchor",
        &head,
    )?;
    let anchor = Inputs::from_iter(
        [
            ("run", 3),
            ("final_cursor", 4),
            ("capacity", 4),
            ("final_clock", 41),
        ]
        .map(|(k, v)| (k.into(), v)),
    );
    append(
        &all,
        &mut frames,
        &mut runs,
        "declare_journal_anchor",
        &anchor,
    )?;
    for (i, kind, epoch, time, key, previous) in [
        (0, 13, SCOPE, 10, KEY, [0; 4]),
        (1, 11, OLD_EPOCH, 10, KEY, [7; 4]),
        (2, 11, NEW_EPOCH, 20, KEY, [0; 4]),
        (3, 12, SCOPE, 30, TRANSIENT_KEY, [0; 4]),
    ] {
        let mut row = Inputs::from_iter(
            [
                ("run", 3),
                ("cursor", i),
                ("capacity", 4),
                ("final_clock", 41),
                ("key_0", i),
                ("final_time_0", time),
            ]
            .map(|(k, v)| (k.into(), v)),
        );
        limbs(
            &mut row,
            "final_header_0",
            [17, 18, 19 | (kind << 32), epoch],
        );
        limbs(&mut row, "final_key_0", key);
        limbs(&mut row, "final_previous_0", previous);
        append(&all, &mut frames, &mut runs, "declare_journal_1", &row)?;
    }
    let boundary = public_boundary(&runs);
    assert!(
        boundary
            .resources
            .sends
            .contains(&vec![108, 3, 0, 30, 4, 4, 41])
    );
    assert!(
        !boundary
            .resources
            .sends
            .iter()
            .chain(&boundary.resources.receives)
            .any(|t| matches!(t[0], 21 | 23 | 24) || (t[0] == 1 && matches!(t[1], 8 | 9 | 10)))
    );
    // The old/new persistent epochs differ, but one warmth and original chain
    // crosses their two SSTORE visits; one transient chain crosses TSTORE/TLOAD.
    for (kind, initial_time, final_time) in [(13, 0, 20), (15, 0, 20), (12, 0, 40)] {
        let initial = boundary
            .resources
            .sends
            .iter()
            .filter(|t| t.len() == 15 && t[1] == kind)
            .collect::<Vec<_>>();
        let final_values = boundary
            .resources
            .receives
            .iter()
            .filter(|t| t.len() == 15 && t[1] == kind)
            .collect::<Vec<_>>();
        assert_eq!(initial.len(), 1);
        assert_eq!(final_values.len(), 1);
        assert_eq!(initial[0][5], SCOPE);
        assert_eq!(initial[0][10], initial_time);
        assert_eq!(final_values[0][10], final_time)
    }
    let persistent_initial = boundary
        .resources
        .sends
        .iter()
        .filter(|t| t.len() == 15 && t[1] == 11)
        .collect::<Vec<_>>();
    assert_eq!(persistent_initial.len(), 2);
    assert!(
        persistent_initial
            .iter()
            .any(|t| t[5] == NEW_EPOCH && t[11..] == [0; 4])
    );
    let counts = frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>();
    let program = link::program(&all, &counts, &boundary)?;
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    std::fs::write(".local/storage-epoch-switch.proof", &proof)?;
    let mut controls = 0;
    for kind in [11, 12, 13, 15] {
        let mut bad = boundary.clone();
        let t = bad
            .resources
            .sends
            .iter_mut()
            .find(|t| t.len() == 15 && t[1] == kind)
            .unwrap();
        t[5] = if kind == 11 { SCOPE } else { NEW_EPOCH };
        rejection(&all, &frames, &bad)?;
        controls += 1;
    }
    let mut changed = store.clone();
    *changed.get_mut("storage_owner_scope_flags").unwrap() ^= 1 << 33;
    let forged = evaluate(&all[find(&all, "opcode_TSTORE_0x5D_variant_1")], &changed)?;
    assert!(forged.admitted);
    let mut bad = frames.clone();
    bad[find(&all, "opcode_TSTORE_0x5D_variant_1")][0] = forged.frame;
    rejection(&all, &bad, &boundary)?;
    controls += 1;
    let report = json!({"native_context_and_client_cases":accepted,"invalid_admission_widths_rejected":rejected,"actual_epoch_switch_fragment_proofs":1,"scope_or_epoch_forgeries_rejected":controls,"proof_bytes":proof.len(),"transaction_scope":SCOPE,"old_persistent_epoch":OLD_EPOCH,"new_persistent_epoch":NEW_EPOCH,"journal_records_closed":4,"scope":"explicit frame/context switch boundaries; actual storage/pricing/journal clients; no CREATE/account-epoch producer or full-transaction claim","layouts":all.iter().map(|c|json!({"name":c.source().name,"primary_words":c.witness_words(),"arithmetic_image_words":c.images().unwrap().matrix.rows.len(),"chiplet_invocations":c.chiplets().len()})).collect::<Vec<_>>()});
    std::fs::write(&args[2], serde_json::to_vec_pretty(&report)?)?;
    println!("{report}");
    Ok(())
}
