pub use rcs::word_chiplets;
pub use rcs::{Error, ErrorPath, ErrorType, K, Result};
#[path = "/home/codex/work/lean-agents/word-arithmetic-migration/.local/kv_word_current.rs"]
mod word;
use std::collections::BTreeMap;
use word::kv::{
    self, KeySelection, OriginalSelection, Owner160, PersistentEntry, PersistentScope, ScopeView,
    TransactionBoundary,
};
use word::link::{self, Boundary};
use word::*;
type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Word = [u64; 4];
type Inputs = BTreeMap<String, u64>;
type State = BTreeMap<(u64, u64, Word), (u64, Word)>;
const OWNER: Owner160 = Owner160 {
    low: 17,
    middle: 18,
    high: u32::MAX as u64,
};
const OLD_EPOCH: u64 = u64::MAX - 1;
const NEW_EPOCH: u64 = u64::MAX;
const FIRST_SCOPE: u64 = (1 << 31) - 2;
const SECOND_SCOPE: u64 = (1 << 31) - 1;
const KEY: Word = [u64::MAX; 4];
const TRANSIENT: Word = [0xde, 0xad, 0xbe, 0xef];
fn put(m: &mut Inputs, n: &str, v: u64) {
    m.insert(n.into(), v);
}
fn limbs(m: &mut Inputs, p: &str, v: Word) {
    for (i, x) in v.into_iter().enumerate() {
        put(m, &format!("{p}_{i}"), x)
    }
}
fn keys() -> Vec<Word> {
    let mut k = (0..14).map(|i| [i, 0, 0, 0]).collect::<Vec<_>>();
    k.extend([[0, 1, 0, 0], [u64::MAX, 0, 0, 0], KEY]);
    k.reverse();
    k
}
fn admission(warm_forgery: bool, final_forgery: bool) -> Result<kv::PublicKvBoundary> {
    let all_keys = keys();
    let one = [KEY];
    let old = all_keys
        .iter()
        .map(|&key| PersistentEntry {
            key,
            initial_value: if key == KEY { [7; 4] } else { [0; 4] },
            final_value: if key == KEY { [8; 4] } else { [0; 4] },
        })
        .collect::<Vec<_>>();
    let new = [PersistentEntry {
        key: KEY,
        initial_value: [0; 4],
        final_value: if final_forgery { [13; 4] } else { [12; 4] },
    }];
    let persistent = [
        PersistentScope {
            run: 2,
            owner: OWNER,
            persistent_epoch: OLD_EPOCH,
            initial_clock: 0,
            final_clock: 100,
            entries: &old,
        },
        PersistentScope {
            run: 2,
            owner: OWNER,
            persistent_epoch: NEW_EPOCH,
            initial_clock: 0,
            final_clock: 100,
            entries: &new,
        },
    ];
    let selected = [KeySelection {
        owner: OWNER,
        keys: &all_keys,
    }];
    let selected2 = [KeySelection {
        owner: OWNER,
        keys: &one,
    }];
    let original = [OriginalSelection {
        owner: OWNER,
        transaction_start_epoch: OLD_EPOCH,
        keys: &all_keys,
    }];
    let original2 = [OriginalSelection {
        owner: OWNER,
        transaction_start_epoch: NEW_EPOCH,
        keys: &one,
    }];
    let mut warm = vec![(OWNER, [3, 0, 0, 0])];
    if warm_forgery {
        warm.push((OWNER, KEY));
    }
    kv::from_admitted(
        &persistent,
        &[
            TransactionBoundary {
                run: 3,
                transaction_scope: FIRST_SCOPE,
                start_clock: 1,
                final_clock: 49,
                transient: &selected,
                warmth: &selected,
                original: &original,
                admitted_warm_slots: &warm,
            },
            TransactionBoundary {
                run: 4,
                transaction_scope: SECOND_SCOPE,
                start_clock: 50,
                final_clock: 100,
                transient: &selected2,
                warmth: &selected2,
                original: &original2,
                admitted_warm_slots: &[],
            },
        ],
    )
}
fn admission_controls() -> Outcome<usize> {
    let empty: &[PersistentEntry] = &[];
    let instance = PersistentScope {
        run: 2,
        owner: OWNER,
        persistent_epoch: OLD_EPOCH,
        initial_clock: 0,
        final_clock: 100,
        entries: empty,
    };
    let mut rejected = 0;
    let duplicate = PersistentScope { run: 3, ..instance };
    assert!(kv::from_admitted(&[instance, duplicate], &[]).is_err());
    rejected += 1;
    let a = PersistentEntry {
        key: KEY,
        initial_value: [7; 4],
        final_value: [7; 4],
    };
    assert!(
        kv::from_admitted(
            &[PersistentScope {
                entries: &[a, a],
                ..instance
            }],
            &[]
        )
        .is_err()
    );
    rejected += 1;
    assert!(
        kv::from_admitted(
            &[PersistentScope {
                owner: Owner160 {
                    high: 1 << 32,
                    ..OWNER
                },
                ..instance
            }],
            &[]
        )
        .is_err()
    );
    rejected += 1;
    assert!(
        kv::from_admitted(
            &[PersistentScope {
                initial_clock: 101,
                ..instance
            }],
            &[]
        )
        .is_err()
    );
    rejected += 1;
    let tx = TransactionBoundary {
        run: 3,
        transaction_scope: 1,
        start_clock: 1,
        final_clock: 49,
        transient: &[],
        warmth: &[],
        original: &[],
        admitted_warm_slots: &[],
    };
    for bad in [
        TransactionBoundary {
            transaction_scope: 1 << 31,
            ..tx
        },
        TransactionBoundary {
            start_clock: 0,
            ..tx
        },
        TransactionBoundary {
            start_clock: 50,
            ..tx
        },
    ] {
        assert!(kv::from_admitted(&[], &[bad]).is_err());
        rejected += 1;
    }
    assert!(
        kv::from_admitted(
            &[],
            &[
                tx,
                TransactionBoundary {
                    run: 4,
                    start_clock: 50,
                    final_clock: 100,
                    ..tx
                }
            ]
        )
        .is_err()
    );
    rejected += 1;
    assert!(
        kv::from_admitted(
            &[],
            &[
                tx,
                TransactionBoundary {
                    transaction_scope: 2,
                    start_clock: 48,
                    final_clock: 100,
                    ..tx
                }
            ]
        )
        .is_err()
    );
    rejected += 1;
    let single = [KEY];
    let missing = [OriginalSelection {
        owner: OWNER,
        transaction_start_epoch: OLD_EPOCH,
        keys: &single,
    }];
    assert!(
        kv::from_admitted(
            &[],
            &[TransactionBoundary {
                original: &missing,
                ..tx
            }]
        )
        .is_err()
    );
    rejected += 1;
    assert!(
        kv::from_admitted(
            &[instance],
            &[TransactionBoundary {
                original: &missing,
                ..tx
            }]
        )
        .is_err()
    );
    rejected += 1;
    let sel = KeySelection {
        owner: OWNER,
        keys: &single,
    };
    assert!(
        kv::from_admitted(
            &[],
            &[TransactionBoundary {
                transient: &[sel, sel],
                ..tx
            }]
        )
        .is_err()
    );
    rejected += 1;
    let slots = admission(false, false)?;
    assert_eq!(slots.scopes.len(), 8);
    let k = &slots.scopes[0].keys;
    assert_eq!(k.first(), Some(&[0; 4]));
    assert_eq!(k.last(), Some(&KEY));
    assert!(
        k.windows(2)
            .all(|w| w[0].iter().rev().cmp(w[1].iter().rev()).is_lt())
    );
    assert!(
        !slots
            .resources
            .sends
            .iter()
            .any(|t| t[0] == 101 && matches!(t[2], 12 | 15))
    );
    Ok(rejected)
}
fn find(all: &[Compiled], name: &str) -> usize {
    all.iter().position(|c| c.source().name == name).unwrap()
}
fn evaluate(c: &Compiled, m: &Inputs) -> Result<Execution> {
    c.evaluate(
        &c.source()
            .inputs
            .iter()
            .map(|w| {
                *m.get(&w.name)
                    .unwrap_or_else(|| panic!("{} missing {}", c.source().name, w.name))
            })
            .collect::<Vec<_>>(),
    )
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
#[derive(Clone)]
struct JournalRow {
    clock: u64,
    values: [Word; 3],
}
struct Journal {
    frontier: u64,
    rows: Vec<JournalRow>,
}
fn initialize_transaction(
    public: &kv::PublicKvBoundary,
    scope: u64,
    state: &mut State,
    snapshots: &mut BTreeMap<(u64, Word), (u64, Word)>,
) {
    for v in public
        .scopes
        .iter()
        .filter(|v| v.resource_scope == scope && v.kind != 11)
    {
        for &key in &v.keys {
            match v.kind {
                12 => {
                    state.insert((12, scope, key), (v.initial_clock, [0; 4]));
                }
                13 => {
                    let fact = public
                        .resources
                        .sends
                        .iter()
                        .find(|t| t[0] == 101 && t[2] == 13 && t[7] == scope && t[8..12] == key)
                        .unwrap();
                    state.insert((13, scope, key), (v.initial_clock, [fact[12], 0, 0, 0]));
                }
                15 => {
                    let (previous, value) = state[&(11, v.transaction_start_epoch, key)];
                    assert!(previous < v.initial_clock);
                    snapshots.insert((scope, key), (previous, value));
                    state.insert(
                        (11, v.transaction_start_epoch, key),
                        (v.initial_clock, value),
                    );
                    state.insert((15, scope, key), (v.initial_clock, value));
                }
                _ => panic!(),
            }
        }
    }
}
fn apply_kv(e: &Execution, state: &mut State) {
    for t in &e.receives {
        if t.len() == 15 && t[0] == 1 && matches!(t[1], 11 | 12 | 13 | 15) {
            assert_eq!(&t[2..5], &OWNER.limbs());
            assert_eq!(
                state[&(t[1], t[5], t[6..10].try_into().unwrap())],
                (t[10], t[11..15].try_into().unwrap())
            );
        }
    }
    for t in &e.sends {
        if t.len() == 15 && t[0] == 1 && matches!(t[1], 11 | 12 | 13 | 15) {
            let k = (t[1], t[5], t[6..10].try_into().unwrap());
            assert!(state[&k].0 < t[10]);
            state.insert(k, (t[10], t[11..15].try_into().unwrap()));
        }
    }
}
fn execute(
    all: &[Compiled],
    frames: &mut [Vec<Vec<u64>>],
    runs: &mut Vec<Execution>,
    state: &mut State,
    journal: &mut Journal,
    opcode: u64,
    run: u64,
    frame: u64,
    clock: u64,
    scope: u64,
    epoch: u64,
    next: Word,
) -> Outcome<()> {
    let mut m = Inputs::from_iter(
        [
            ("run", run),
            ("frame", frame),
            ("code", 100 + frame),
            ("clock", clock),
            ("pc", 1),
            ("hot", 100000 | (2 << 32)),
            ("code_size", 2),
            ("top_time", 0),
            ("lower_time", 0),
            ("code_time", 0),
            ("storage_owner_low", OWNER.low),
            ("storage_owner_middle", OWNER.middle),
            ("storage_owner_scope_flags", OWNER.high | (scope << 33)),
            ("storage_persistent_epoch", epoch),
            ("storage_context_time", 0),
            ("storage_value_time", 0),
            ("storage_warm_time", 0),
            ("storage_original_time", 0),
            ("storage_refund", 0),
            ("storage_refund_time", 0),
            ("storage_charge", 0),
            ("storage_refund_delta", 0),
            ("journal_top", journal.rows.len() as u64),
            ("journal_frontier", journal.frontier),
            ("journal_time", 0),
            ("journal_warm_time", 0),
            ("journal_store_time", 0),
        ]
        .map(|(k, v)| (k.into(), v)),
    );
    for (p, v) in [
        ("code_word", [0, 0, 0, opcode << 56]),
        ("stack_top", KEY),
        ("stack_lower", next),
    ] {
        limbs(&mut m, p, v)
    }
    let (name, price) = if opcode == 0x55 {
        let (current_time, current) = state[&(11, epoch, KEY)];
        let (original_time, original) = state[&(15, scope, KEY)];
        let (warm_time, warm) = state[&(13, scope, KEY)];
        assert!(warm[0] <= 1);
        for (p, v) in [("storage_current", current), ("storage_original", original)] {
            limbs(&mut m, p, v)
        }
        for (n, v) in [
            ("storage_value_time", current_time),
            ("storage_original_time", original_time),
            ("storage_warm_time", warm_time),
        ] {
            put(&mut m, n, v)
        }
        let arguments = [
            original.to_vec(),
            current.to_vec(),
            next.to_vec(),
            vec![warm[0]],
        ]
        .concat();
        let i = find(all, "helper_SSTORE_0x55_pricing");
        let helper_m = all[i]
            .source()
            .inputs
            .iter()
            .zip(&arguments)
            .map(|(w, &v)| (w.name.clone(), v))
            .collect();
        let q = append(all, frames, runs, "helper_SSTORE_0x55_pricing", &helper_m)?;
        put(&mut m, "storage_charge", q.outputs[0]);
        put(&mut m, "storage_refund_delta", q.outputs[1]);
        (
            if warm[0] == 0 {
                "opcode_SSTORE_0x55_cold_changed"
            } else {
                "opcode_SSTORE_0x55_warm_changed"
            },
            q.outputs[0],
        )
    } else {
        let (time, value) = state[&(12, scope, KEY)];
        put(&mut m, "storage_value_time", time);
        limbs(
            &mut m,
            if opcode == 0x5d {
                "storage_previous"
            } else {
                "storage_value"
            },
            value,
        );
        (
            if opcode == 0x5d {
                "opcode_TSTORE_0x5D_variant_1"
            } else {
                "opcode_TLOAD_0x5C_variant_1"
            },
            100,
        )
    };
    let e = append(all, frames, runs, name, &m)?;
    apply_kv(&e, state);
    if opcode == 0x5c {
        assert_eq!(e.outputs, if run == 3 { TRANSIENT } else { [0; 4] });
    }
    let mut new_rows = BTreeMap::<u64, [Word; 3]>::new();
    for t in &e.sends {
        if t[0] == 1 && matches!(t[1], 8 | 9 | 10) {
            new_rows.entry(t[3]).or_insert([[0; 4]; 3])[(t[1] - 8) as usize] =
                t[5..9].try_into().unwrap();
        }
    }
    for (index, values) in new_rows {
        assert_eq!(index, journal.rows.len() as u64);
        let kind = values[0][2] >> 32;
        assert_eq!(values[0][3], if kind == 11 { epoch } else { scope });
        journal.rows.push(JournalRow { clock, values });
        journal.frontier = clock;
    }
    let mut stop = m;
    put(&mut stop, "clock", clock + 1);
    put(&mut stop, "pc", 2);
    put(
        &mut stop,
        "hot",
        100000 - price | if opcode == 0x5c { 2 << 32 } else { 0 },
    );
    append(all, frames, runs, "opcode_STOP_0x00_variant_1", &stop)?;
    Ok(())
}
fn context(v: &ScopeView, anchor: bool) -> Inputs {
    let mut m = Inputs::from_iter(
        [
            ("run", v.run),
            ("owner_low", v.owner.low),
            ("owner_middle", v.owner.middle),
            ("owner_high", v.owner.high),
            (
                if v.kind == 11 {
                    "persistent_epoch"
                } else {
                    "transaction_scope"
                },
                v.resource_scope,
            ),
            ("initial_clock", v.initial_clock),
            ("final_clock", v.final_clock),
            ("transaction_start_epoch", v.transaction_start_epoch),
        ]
        .map(|(k, v)| (k.into(), v)),
    );
    put(
        &mut m,
        if anchor { "final_seen" } else { "seen" },
        u64::from(anchor && !v.keys.is_empty()),
    );
    limbs(
        &mut m,
        if anchor { "final_key" } else { "previous_key" },
        if anchor {
            v.keys.last().copied().unwrap_or([0; 4])
        } else {
            [0; 4]
        },
    );
    m
}
fn family(kind: u64) -> &'static str {
    match kind {
        11 => "persistent_kv",
        12 => "transient_kv",
        13 => "slot_warmth",
        15 => "original_snapshot",
        _ => panic!(),
    }
}
fn boundary(runs: &[Execution], public: &kv::PublicKvBoundary) -> Boundary {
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
        if n == 0 || t[0] == 111 || (t[0] == 101 && t[1] == 3) {
            continue;
        }
        assert!(
            t[0] != 112
                && !matches!(t[0], 21 | 23 | 24)
                && !(t[0] == 1 && matches!(t[1], 8 | 9 | 10 | 11 | 12 | 13 | 15)),
            "unclosed {t:?}: {n}"
        );
        for _ in 0..n.unsigned_abs() {
            if n < 0 {
                b.resources.sends.push(t.clone())
            } else {
                b.resources.receives.push(t.clone())
            }
        }
    }
    b.resources
        .sends
        .extend(public.resources.sends.iter().cloned());
    b
}
fn reject(all: &[Compiled], frames: &[Vec<Vec<u64>>], b: &Boundary) -> Outcome<()> {
    let p = link::program(
        all,
        &frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>(),
        b,
    )?;
    if let Ok(q) = p.prove(frames) {
        assert!(!p.verify(&q))
    }
    Ok(())
}
fn main() -> Outcome<()> {
    parallel::set_num_threads(4);
    parallel::init();
    let native_admission = admission_controls()?;
    let source: Vec<Source> =
        serde_json::from_str(&std::fs::read_to_string(".local/kv-program-sources.json")?)?;
    let all = compile_library(&serde_json::to_string(&source)?, &BTreeMap::new())?;
    assert_eq!(all.len(), 26);
    let public = admission(false, false)?;
    let mut state = State::new();
    for t in &public.resources.sends {
        if t[0] == 101 && t[2] == 11 {
            state.insert(
                (11, t[7], t[8..12].try_into().unwrap()),
                (0, t[12..16].try_into().unwrap()),
            );
        }
    }
    let mut frames = vec![vec![]; all.len()];
    let mut runs = vec![];
    let mut snapshots = BTreeMap::new();
    let mut journals = [
        Journal {
            frontier: 1,
            rows: vec![],
        },
        Journal {
            frontier: 50,
            rows: vec![],
        },
    ];
    initialize_transaction(&public, FIRST_SCOPE, &mut state, &mut snapshots);
    for (opcode, frame, clock, epoch, next) in [
        (0x55, 5, 10, OLD_EPOCH, [8; 4]),
        (0x5d, 6, 20, OLD_EPOCH, TRANSIENT),
        (0x5c, 7, 30, NEW_EPOCH, [0; 4]),
        (0x55, 8, 40, NEW_EPOCH, [11; 4]),
    ] {
        execute(
            &all,
            &mut frames,
            &mut runs,
            &mut state,
            &mut journals[0],
            opcode,
            3,
            frame,
            clock,
            FIRST_SCOPE,
            epoch,
            next,
        )?;
    }
    initialize_transaction(&public, SECOND_SCOPE, &mut state, &mut snapshots);
    assert_eq!(snapshots[&(SECOND_SCOPE, KEY)].1, [11; 4]);
    for (opcode, frame, clock, next) in [(0x55, 9, 60, [12; 4]), (0x5c, 10, 70, [0; 4])] {
        execute(
            &all,
            &mut frames,
            &mut runs,
            &mut state,
            &mut journals[1],
            opcode,
            4,
            frame,
            clock,
            SECOND_SCOPE,
            NEW_EPOCH,
            next,
        )?;
    }
    assert_eq!(state[&(11, OLD_EPOCH, KEY)].1, [8; 4]);
    assert_eq!(state[&(11, NEW_EPOCH, KEY)].1, [12; 4]);
    assert_eq!(state[&(15, FIRST_SCOPE, KEY)].1, [7; 4]);
    assert_eq!(state[&(15, SECOND_SCOPE, KEY)].1, [11; 4]);
    let mut provider_records = vec![];
    for v in &public.scopes {
        let a = context(v, true);
        append(
            &all,
            &mut frames,
            &mut runs,
            &format!("declare_{}_anchor", family(v.kind)),
            &a,
        )?;
        let mut previous = [0; 4];
        let mut offset = 0;
        while offset < v.keys.len() {
            let count = if v.keys.len() - offset >= 16 { 16 } else { 1 };
            let mut m = context(v, false);
            put(&mut m, "seen", u64::from(offset != 0));
            limbs(&mut m, "previous_key", previous);
            for row in 0..count {
                let key = v.keys[offset + row];
                limbs(&mut m, &format!("key_{row}"), key);
                let (time, value) = state[&(v.kind, v.resource_scope, key)];
                put(&mut m, &format!("final_time_{row}"), time);
                match v.kind {
                    11 => {
                        let fact = public
                            .resources
                            .sends
                            .iter()
                            .find(|t| {
                                t[0] == 101
                                    && t[2] == 11
                                    && t[7] == v.resource_scope
                                    && t[8..12] == key
                            })
                            .unwrap();
                        limbs(
                            &mut m,
                            &format!("initial_value_{row}"),
                            fact[12..16].try_into().unwrap(),
                        );
                        limbs(&mut m, &format!("final_value_{row}"), value);
                    }
                    12 => limbs(&mut m, &format!("final_value_{row}"), value),
                    13 => {
                        let fact = public
                            .resources
                            .sends
                            .iter()
                            .find(|t| {
                                t[0] == 101
                                    && t[2] == 13
                                    && t[7] == v.resource_scope
                                    && t[8..12] == key
                            })
                            .unwrap();
                        put(&mut m, &format!("initial_warm_{row}"), fact[12]);
                        put(&mut m, &format!("final_warm_{row}"), value[0]);
                    }
                    15 => {
                        let (previous, value) = snapshots[&(v.resource_scope, key)];
                        put(&mut m, &format!("persistent_time_{row}"), previous);
                        limbs(&mut m, &format!("snapshot_value_{row}"), value);
                    }
                    _ => panic!(),
                }
            }
            let name = format!("declare_{}_{}", family(v.kind), count);
            let i = find(&all, &name);
            let pos = frames[i].len();
            append(&all, &mut frames, &mut runs, &name, &m)?;
            provider_records.push((i, pos, v.kind, count, m));
            previous = v.keys[offset + count - 1];
            offset += count;
        }
    }
    for (j, journal) in journals.iter().enumerate() {
        let run = 3 + j as u64;
        let initial = if j == 0 { 1 } else { 50 };
        let final_clock = if j == 0 { 49 } else { 100 };
        let capacity = journal.rows.len() as u64;
        let h = Inputs::from_iter(
            [
                ("run", run),
                ("initial_frontier", initial),
                ("final_frontier", journal.frontier),
                ("final_top", capacity),
                ("capacity", capacity),
                ("final_clock", final_clock),
            ]
            .map(|(k, v)| (k.into(), v)),
        );
        append(
            &all,
            &mut frames,
            &mut runs,
            "declare_journal_head_anchor",
            &h,
        )?;
        let a = Inputs::from_iter(
            [
                ("run", run),
                ("final_cursor", capacity),
                ("capacity", capacity),
                ("final_clock", final_clock),
            ]
            .map(|(k, v)| (k.into(), v)),
        );
        append(&all, &mut frames, &mut runs, "declare_journal_anchor", &a)?;
        for (i, r) in journal.rows.iter().enumerate() {
            let mut m = Inputs::from_iter(
                [
                    ("run", run),
                    ("cursor", i as u64),
                    ("capacity", capacity),
                    ("final_clock", final_clock),
                    ("key_0", i as u64),
                    ("final_time_0", r.clock),
                ]
                .map(|(k, v)| (k.into(), v)),
            );
            for (p, v) in ["final_header_0", "final_key_0", "final_previous_0"]
                .into_iter()
                .zip(r.values)
            {
                limbs(&mut m, p, v)
            }
            append(&all, &mut frames, &mut runs, "declare_journal_1", &m)?;
        }
    }
    assert!(frames[..12].iter().all(|v| !v.is_empty()));
    let b = boundary(&runs, &public);
    let program = link::program(
        &all,
        &frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>(),
        &b,
    )?;
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    std::fs::write(".local/kv-connected.proof", &proof)?;
    let mut native = 0;
    for (i, _, kind, count, m) in &provider_records {
        let mut bad = m.clone();
        put(&mut bad, "final_time_0", m["final_clock"] + 1);
        assert!(!evaluate(&all[*i], &bad)?.admitted);
        native += 1;
        if *count == 16 {
            let mut bad = m.clone();
            let k = [m["key_0_0"], m["key_0_1"], m["key_0_2"], m["key_0_3"]];
            limbs(&mut bad, "key_1", k);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
        }
        if *kind == 15 {
            let mut bad = m.clone();
            put(&mut bad, "persistent_time_0", m["initial_clock"]);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
        }
        if *kind == 13 {
            let mut bad = m.clone();
            put(&mut bad, "initial_warm_0", 2);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
        }
    }
    let (i, pos, _, _, m) = provider_records
        .iter()
        .find(|(_, _, kind, count, m)| {
            *kind == 15 && *count == 1 && m["transaction_scope"] == FIRST_SCOPE
        })
        .unwrap();
    let mut forged = m.clone();
    *forged.get_mut("snapshot_value_0_0").unwrap() ^= 1;
    let e = evaluate(&all[*i], &forged)?;
    assert!(e.admitted);
    let mut bad = frames.clone();
    bad[*i][*pos] = e.frame;
    reject(&all, &bad, &b)?;
    let mut negatives = 1;
    for forged_public in [admission(true, false)?, admission(false, true)?] {
        let altered = boundary(&runs, &forged_public);
        reject(&all, &frames, &altered)?;
        negatives += 1;
    }
    let mut missing = b.clone();
    let index = missing
        .resources
        .sends
        .iter()
        .position(|t| t[0] == 111 && t[1] == 11)
        .unwrap();
    missing.resources.sends.remove(index);
    reject(&all, &frames, &missing)?;
    negatives += 1;
    let mut late = m.clone();
    put(&mut late, "initial_clock", 11);
    let e = evaluate(&all[*i], &late)?;
    assert!(e.admitted);
    let mut bad = frames.clone();
    bad[*i][*pos] = e.frame;
    reject(&all, &bad, &b)?;
    negatives += 1;
    let mut wrong_epoch = m.clone();
    put(&mut wrong_epoch, "transaction_start_epoch", NEW_EPOCH);
    let e = evaluate(&all[*i], &wrong_epoch)?;
    assert!(e.admitted);
    let mut bad = frames.clone();
    bad[*i][*pos] = e.frame;
    reject(&all, &bad, &b)?;
    negatives += 1;
    std::fs::write(
        ".local/kv-layouts.json",
        serde_json::to_vec(
            &all[..12]
                .iter()
                .map(Compiled::public_description)
                .collect::<Vec<_>>(),
        )?,
    )?;
    let summary = serde_json::json!({"provider_sources":12,"all_provider_bodies_exercised":true,"complete_connected_whir_proofs_accepted":1,"proof_bytes":proof.len(),"transactions":2,"persistent_epochs":2,"actual_storage_opcode_visits":6,"journal_rows_closed":6,"native_admission_rejections":native_admission,"native_bounds_order_or_warmth_rejections":native,"fresh_forged_snapshot_fact_scope_or_missing_authority_proofs_rejected":negatives,"scope":"continuous persistent histories across transactions, original snapshots read actual start-epoch histories, transaction-local state persists across explicit epoch-switch boundary then resets under the next fresh transaction scope; explicit stack/code/context/control/refund and admission boundaries; no CREATE producer or full-block/state-root/transaction-signature authentication claim"});
    std::fs::write(
        ".local/kv-validation.json",
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{summary}");
    Ok(())
}
