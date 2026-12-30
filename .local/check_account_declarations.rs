pub use rcs::word_chiplets;
pub use rcs::{Error, ErrorPath, ErrorType, K, Result};
#[path = "/home/codex/work/lean-agents/word-arithmetic-migration/.local/account_word_current.rs"]
mod word;
use std::collections::BTreeMap;
use word::accounts::{
    self, ExecutionBoundary, RawAccountBoundary, RawAccountState, RealAccountFields,
    TransactionBoundary, VmBindings,
};
use word::kv::Owner160;
use word::link::{self, Boundary};
use word::*;
type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inputs = BTreeMap<String, u64>;
fn put(m: &mut Inputs, n: &str, v: u64) {
    m.insert(n.into(), v);
}
fn limbs(m: &mut Inputs, p: &str, v: [u64; 4]) {
    for (i, x) in v.into_iter().enumerate() {
        put(m, &format!("{p}_{i}"), x)
    }
}
fn owner(i: usize) -> Owner160 {
    Owner160 {
        low: i as u64,
        middle: u64::MAX - i as u64,
        high: if i % 2 == 0 { u32::MAX as u64 } else { 0 },
    }
}
fn state(i: usize) -> RawAccountState {
    let exists = i % 3 != 0;
    let size = if i % 3 == 2 { 24576 } else { 0 };
    RawAccountState {
        account: RealAccountFields {
            balance: if exists {
                [i as u64, u64::MAX, 3, 4]
            } else {
                [0; 4]
            },
            code_hash: if !exists {
                [0; 4]
            } else if size == 0 {
                accounts::EMPTY_CODE_HASH
            } else {
                [i as u64, 6, 7, u64::MAX]
            },
            nonce: if exists { u64::MAX - i as u64 } else { 0 },
            exists,
        },
        vm: VmBindings {
            code_owner: if size == 0 { 0 } else { 1000 + i as u64 },
            full_code_size: size,
            persistent_epoch: u64::MAX - i as u64,
        },
    }
}
fn records() -> Vec<RawAccountBoundary> {
    (0..17)
        .map(|i| RawAccountBoundary {
            owner: owner(i),
            initial: state(i),
            final_state: state(i),
        })
        .collect()
}
fn admission(records: &[RawAccountBoundary]) -> Result<accounts::PublicAccountBoundary> {
    let owners = records.iter().map(|v| v.owner).collect::<Vec<_>>();
    let warm = [owners[0], owners[16]];
    let one = [owners[0]];
    accounts::from_admitted(
        ExecutionBoundary {
            run: 77,
            initial_clock: 0,
            final_clock: 100,
            accounts: records,
        },
        &[
            TransactionBoundary {
                transaction_scope: (1 << 31) - 1,
                start_clock: 1,
                final_clock: 80,
                warmth_owners: &owners,
                lifecycle_owners: &owners,
                admitted_warm_accounts: &warm,
            },
            TransactionBoundary {
                transaction_scope: 0,
                start_clock: 81,
                final_clock: 100,
                warmth_owners: &one,
                lifecycle_owners: &one,
                admitted_warm_accounts: &[],
            },
        ],
    )
}
fn admission_controls() -> Outcome<usize> {
    let records = records();
    let r = records[1];
    let execution = ExecutionBoundary {
        run: 77,
        initial_clock: 0,
        final_clock: 100,
        accounts: &records,
    };
    let mut count = 0;
    let duplicate = [r, r];
    assert!(
        accounts::from_admitted(
            ExecutionBoundary {
                accounts: &duplicate,
                ..execution
            },
            &[]
        )
        .is_err()
    );
    count += 1;
    let mut bad = records.clone();
    bad[1].owner.high = 1 << 32;
    assert!(admission(&bad).is_err());
    count += 1;
    for size in [24577, 1 << 32, u64::MAX] {
        let mut bad = records.clone();
        bad[1].initial.vm.full_code_size = size;
        assert!(admission(&bad).is_err());
        count += 1;
    }
    let absent = records[0].initial;
    for bad in [
        RawAccountState {
            account: RealAccountFields {
                nonce: 1,
                ..absent.account
            },
            ..absent
        },
        RawAccountState {
            account: RealAccountFields {
                code_hash: accounts::EMPTY_CODE_HASH,
                ..absent.account
            },
            ..absent
        },
    ] {
        assert!(bad.validate().is_err());
        count += 1;
    }
    let empty = records[1].initial;
    for bad in [
        RawAccountState {
            account: RealAccountFields {
                code_hash: [0; 4],
                ..empty.account
            },
            ..empty
        },
        RawAccountState {
            vm: VmBindings {
                code_owner: 9,
                ..empty.vm
            },
            ..empty
        },
    ] {
        assert!(bad.validate().is_err());
        count += 1;
    }
    let full = records[2].initial;
    assert!(
        RawAccountState {
            vm: VmBindings {
                code_owner: 0,
                ..full.vm
            },
            ..full
        }
        .validate()
        .is_err()
    );
    count += 1;
    let mut bad = records.clone();
    bad[2].final_state.account.code_hash[0] ^= 1;
    assert!(admission(&bad).is_err());
    count += 1;
    let mut bad = records.clone();
    bad[1].final_state = RawAccountState {
        account: absent.account,
        vm: VmBindings {
            persistent_epoch: bad[1].initial.vm.persistent_epoch,
            ..absent.vm
        },
    };
    assert!(admission(&bad).is_err());
    count += 1;
    let owners = [r.owner];
    let tx = TransactionBoundary {
        transaction_scope: 1,
        start_clock: 1,
        final_clock: 80,
        warmth_owners: &owners,
        lifecycle_owners: &owners,
        admitted_warm_accounts: &owners,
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
            final_clock: 101,
            ..tx
        },
    ] {
        assert!(accounts::from_admitted(execution, &[bad]).is_err());
        count += 1;
    }
    assert!(
        accounts::from_admitted(
            execution,
            &[
                tx,
                TransactionBoundary {
                    start_clock: 81,
                    final_clock: 100,
                    ..tx
                }
            ]
        )
        .is_err()
    );
    count += 1;
    assert!(
        accounts::from_admitted(
            execution,
            &[
                tx,
                TransactionBoundary {
                    transaction_scope: 2,
                    start_clock: 79,
                    final_clock: 100,
                    ..tx
                }
            ]
        )
        .is_err()
    );
    count += 1;
    let dup = [r.owner, r.owner];
    for bad in [
        TransactionBoundary {
            warmth_owners: &dup,
            ..tx
        },
        TransactionBoundary {
            lifecycle_owners: &dup,
            ..tx
        },
    ] {
        assert!(accounts::from_admitted(execution, &[bad]).is_err());
        count += 1;
    }
    Ok(count)
}
fn state_inputs(m: &mut Inputs, p: &str, row: usize, s: RawAccountState) {
    limbs(m, &format!("{p}_balance_{row}"), s.account.balance);
    limbs(m, &format!("{p}_code_hash_{row}"), s.account.code_hash);
    for (n, v) in [
        ("nonce", s.account.nonce),
        ("code_owner", s.vm.code_owner),
        ("full_code_size", s.vm.full_code_size),
        ("exists", u64::from(s.account.exists)),
        ("persistent_epoch", s.vm.persistent_epoch),
    ] {
        put(m, &format!("{p}_{n}_{row}"), v)
    }
}
fn owner_inputs(m: &mut Inputs, row: usize, o: Owner160) {
    for (n, v) in [("low", o.low), ("middle", o.middle), ("high", o.high)] {
        put(m, &format!("owner_{n}_{row}"), v)
    }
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
    name: &str,
    m: &Inputs,
) -> Outcome<(usize, usize, Execution)> {
    let i = all.iter().position(|c| c.source().name == name).unwrap();
    let e = evaluate(&all[i], m)?;
    assert!(e.admitted, "{name}: {m:?}");
    let p = frames[i].len();
    frames[i].push(e.frame.clone());
    Ok((i, p, e))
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
    let records = records();
    let public = admission(&records)?;
    let source: Vec<Source> = serde_json::from_str(&std::fs::read_to_string(
        ".local/account-profile-sources.json",
    )?)?;
    let all = compile_library(&serde_json::to_string(&source)?, &BTreeMap::new())?;
    assert_eq!(all.len(), 6);
    let mut frames = vec![vec![]; 6];
    let mut runs = vec![];
    let mut cases = vec![];
    let mut offset = 0;
    while offset < records.len() {
        let n = if records.len() - offset >= 16 { 16 } else { 1 };
        let mut m = Inputs::from_iter(
            [("run", 77), ("initial_clock", 0), ("final_clock", 100)].map(|(k, v)| (k.into(), v)),
        );
        for row in 0..n {
            let r = records[offset + row];
            owner_inputs(&mut m, row, r.owner);
            state_inputs(&mut m, "initial", row, r.initial);
            state_inputs(&mut m, "final", row, r.final_state);
            for field in ["balance", "hash", "metadata"] {
                put(&mut m, &format!("{field}_final_time_{row}"), 0)
            }
        }
        let (i, p, e) = append(
            &all,
            &mut frames,
            &format!("declare_account_fields_{n}"),
            &m,
        )?;
        for row in 0..n {
            let r = records[offset + row];
            let metadata = e
                .sends
                .iter()
                .find(|t| t.len() == 15 && t[1] == 16 && t[2..5] == r.owner.limbs() && t[6] == 2)
                .unwrap();
            assert_eq!(&metadata[11..15], &r.initial.metadata_payload()?);
        }
        runs.push(e);
        cases.push((i, p, 16, n, m));
        offset += n;
    }
    for tx in &public.transactions {
        for kind in [14, 22] {
            let count = if kind == 14 {
                tx.warmth.len()
            } else {
                tx.lifecycle.len()
            };
            let mut offset = 0;
            while offset < count {
                let n = if count - offset >= 16 { 16 } else { 1 };
                let mut m = Inputs::from_iter(
                    [
                        ("run", 77),
                        ("transaction_scope", tx.transaction_scope),
                        ("initial_clock", tx.start_clock),
                        ("final_clock", tx.final_clock),
                    ]
                    .map(|(k, v)| (k.into(), v)),
                );
                for row in 0..n {
                    let o = if kind == 14 {
                        tx.warmth[offset + row].0
                    } else {
                        tx.lifecycle[offset + row]
                    };
                    owner_inputs(&mut m, row, o);
                    if kind == 14 {
                        let warm = u64::from(tx.warmth[offset + row].1);
                        for (name, value) in [
                            ("initial_warm", warm),
                            ("final_warm", warm),
                            ("warm_final_time", tx.start_clock),
                        ] {
                            put(&mut m, &format!("{name}_{row}"), value)
                        }
                    } else {
                        for name in ["created", "destroyed", "empty_touch", "sticky_ripemd_touch"] {
                            put(&mut m, &format!("final_{name}_{row}"), 0);
                            put(&mut m, &format!("{name}_final_time_{row}"), tx.start_clock)
                        }
                    }
                }
                let name = format!(
                    "declare_account_{}_{n}",
                    if kind == 14 { "warmth" } else { "lifecycle" }
                );
                let (i, p, e) = append(&all, &mut frames, &name, &m)?;
                runs.push(e);
                cases.push((i, p, kind, n, m));
                offset += n;
            }
        }
    }
    assert!(frames.iter().all(|v| !v.is_empty()));
    let mut net = BTreeMap::<Vec<u64>, i32>::new();
    for e in &runs {
        for t in &e.receives {
            *net.entry(t.clone()).or_default() -= 1
        }
        for t in &e.sends {
            *net.entry(t.clone()).or_default() += 1
        }
    }
    assert!(
        net.iter()
            .all(|(t, &n)| n == 0 || t[0] == 101 && t[1] == 4 && n == -1)
    );
    let mut b = Boundary::default();
    b.resources.sends = public.resources.sends.clone();
    let program = link::program(
        &all,
        &frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>(),
        &b,
    )?;
    let proof = program.prove(&frames)?;
    assert!(program.verify(&proof));
    std::fs::write(".local/account-profile.proof", &proof)?;
    let mut native = 0;
    for (i, _, kind, _, m) in &cases {
        let time = match kind {
            16 => "metadata_final_time_0",
            14 => "warm_final_time_0",
            _ => "created_final_time_0",
        };
        let mut bad = m.clone();
        put(&mut bad, time, m["final_clock"] + 1);
        assert!(!evaluate(&all[*i], &bad)?.admitted);
        native += 1;
        let mut bad = m.clone();
        put(&mut bad, "owner_high_0", 1 << 32);
        assert!(!evaluate(&all[*i], &bad)?.admitted);
        native += 1;
        if *kind != 16 {
            let mut bad = m.clone();
            put(&mut bad, "transaction_scope", 1 << 31);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
            let mut bad = m.clone();
            put(&mut bad, time, m["initial_clock"] - 1);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
        }
    }
    let (i, p, _, _, m) = cases
        .iter()
        .find(|(_, _, k, n, _)| *k == 16 && *n == 1)
        .unwrap();
    for field in ["initial_full_code_size_0", "final_full_code_size_0"] {
        for value in [24577, 1 << 32, u64::MAX] {
            let mut bad = m.clone();
            put(&mut bad, field, value);
            assert!(!evaluate(&all[*i], &bad)?.admitted);
            native += 1;
        }
    }
    for field in ["initial_exists_0", "final_exists_0"] {
        let mut bad = m.clone();
        put(&mut bad, field, 2);
        assert!(!evaluate(&all[*i], &bad)?.admitted);
        native += 1;
    }
    let mut bad_inputs = m.clone();
    *bad_inputs.get_mut("initial_persistent_epoch_0").unwrap() ^= 1;
    let altered = evaluate(&all[*i], &bad_inputs)?;
    assert!(altered.admitted);
    let mut bad = frames.clone();
    bad[*i][*p] = altered.frame;
    reject(&all, &bad, &b)?;
    let mut negatives = 1;
    let mut bad_inputs = m.clone();
    *bad_inputs.get_mut("final_balance_0_0").unwrap() ^= 1;
    let altered = evaluate(&all[*i], &bad_inputs)?;
    assert!(altered.admitted);
    let mut bad = frames.clone();
    bad[*i][*p] = altered.frame;
    reject(&all, &bad, &b)?;
    negatives += 1;
    let (i, p, _, _, m) = cases
        .iter()
        .find(|(_, _, k, n, _)| *k == 16 && *n == 16)
        .unwrap();
    let mut duplicate = m.clone();
    owner_inputs(&mut duplicate, 1, records[0].owner);
    state_inputs(&mut duplicate, "initial", 1, records[0].initial);
    state_inputs(&mut duplicate, "final", 1, records[0].final_state);
    for field in ["balance", "hash", "metadata"] {
        put(&mut duplicate, &format!("{field}_final_time_1"), 0);
    }
    let altered = evaluate(&all[*i], &duplicate)?;
    assert!(altered.admitted);
    let mut bad = frames.clone();
    bad[*i][*p] = altered.frame;
    reject(&all, &bad, &b)?;
    negatives += 1;
    let mut bad_fact = b.clone();
    let fact = bad_fact
        .resources
        .sends
        .iter_mut()
        .find(|t| t[2] == 14)
        .unwrap();
    *fact.last_mut().unwrap() ^= 1;
    reject(&all, &frames, &bad_fact)?;
    negatives += 1;
    let mut missing = b.clone();
    let index = missing
        .resources
        .sends
        .iter()
        .position(|t| t[2] == 22)
        .unwrap();
    missing.resources.sends.remove(index);
    reject(&all, &frames, &missing)?;
    negatives += 1;
    let (i, p, _, _, m) = cases.iter().find(|(_, _, k, _, _)| *k == 22).unwrap();
    let mut wrong_scope = m.clone();
    put(&mut wrong_scope, "transaction_scope", 7);
    let altered = evaluate(&all[*i], &wrong_scope)?;
    assert!(altered.admitted);
    let mut bad = frames.clone();
    bad[*i][*p] = altered.frame;
    reject(&all, &bad, &b)?;
    negatives += 1;
    std::fs::write(
        ".local/account-profile-layouts.json",
        serde_json::to_vec(
            &all.iter()
                .map(Compiled::public_description)
                .collect::<Vec<_>>(),
        )?,
    )?;
    let summary = serde_json::json!({"provider_sources":6,"all_bodies_exercised":true,"current_account_owners":17,"transaction_scopes":2,"native_admission_rejections":native_admission,"native_owner_scope_bit_size_or_time_rejections":native,"complete_provider_whir_proofs_accepted":1,"locally_valid_forged_fact_scope_epoch_duplicate_or_missing_authority_proofs_rejected":negatives,"proof_bytes":proof.len(),"scope":"fixed raw execution profile declarations with coincident unchanged history endpoints; no account opcode/client transition, settlement/allocator action, RLP/state-root authentication, transaction signature or full-block validation claim"});
    std::fs::write(
        ".local/account-profile-validation.json",
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{summary}");
    Ok(())
}
