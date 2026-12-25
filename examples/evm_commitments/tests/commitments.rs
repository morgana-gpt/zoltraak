#[path = "../../common/evm.rs"]
mod checks;
#[path = "../../common/envelope.rs"]
mod envelope;
use alloy_primitives::{Address, B256, U256, keccak256};
use alloy_rlp::encode;
use alloy_trie::root::ordered_trie_root_encoded;
use envelope::{list, number, scalar, typed, word};
use evm::Coordinator;
use rcs::{Statement, dsl::build::BuiltProgram};

fn accrue(bloom: &mut [u8; 256], item: &[u8]) {
    let digest = keccak256(item);
    for pair in digest[..6].chunks_exact(2) {
        let bit = u16::from_be_bytes(pair.try_into().unwrap()) as usize & 2047;
        bloom[255 - bit / 8] |= 1 << (bit % 8);
    }
}

fn receipt(kind: u8, success: bool) -> (Vec<u8>, [u8; 256]) {
    let mut bloom = [0; 256];
    let mut logs = Vec::new();
    if success {
        let emitter = Address::from_word(B256::from(U256::from_limbs(word(0x456))));
        let mut memory = vec![];
        for i in 0..3 {
            memory.extend((0x8055u64 + i).to_le_bytes().repeat(4));
        }
        for (n, off, len) in program::LOGS {
            accrue(&mut bloom, emitter.as_slice());
            let topics: Vec<_> = (1..=n)
                .map(|i| {
                    let topic = U256::from(i).to_be_bytes::<32>();
                    accrue(&mut bloom, &topic);
                    encode(topic)
                })
                .collect();
            let data = &memory[off as usize..(off + len) as usize];
            logs.push(list(&[
                encode(emitter.as_slice()),
                list(&topics),
                encode(data),
            ]));
        }
    }
    let raw = typed(
        kind,
        &[
            encode(success as u64),
            scalar(&program::GAS.to_be_bytes()),
            encode(bloom.as_slice()),
            list(&logs),
        ],
    );
    (raw, bloom)
}

fn execute(p: &BuiltProgram, n: usize, kind: u8, ok: bool) -> (writer::Witness, Statement) {
    let mut state = Coordinator::default();
    let inputs: Vec<_> = (0..n)
        .map(|i| {
            let size = [2, 26, 27, 28, 29, 30, 31, 32, 55, 56, 135, 136, 257][i % 13];
            let bytes: Vec<_> = (0..size).map(|j| (i * 17 + j * 7) as u8).collect();
            state.supply_input(bytes.clone());
            bytes
        })
        .collect();
    let args = [n as u64, kind.into(), ok.into()];
    let (rows, []) = witness::wg1(&mut state, &args);
    let w = checks::write(&rows, 2);
    let (raw, bloom) = receipt(kind, ok);
    let mut result = vec![0x1400];
    result.extend(args);
    result.extend(number(ordered_trie_root_encoded(&inputs).as_slice()));
    result.extend(number(ordered_trie_root_encoded(&[raw]).as_slice()));
    result.extend(
        bloom
            .chunks_exact(8)
            .map(|v| u64::from_le_bytes(v.try_into().unwrap())),
    );
    let st = Statement {
        counts: w.components.iter().map(|c| c.count as u32).collect(),
        left: vec![result],
        right: vec![],
        log_inv_rate: 1,
    };
    assert!(
        checks::balanced(p, &w, st.left.clone(), vec![]),
        "items={n}, kind={kind}, ok={ok}"
    );
    (w, st)
}

#[test]
fn compare_independent_commitments() {
    checks::generated(|| {
        let p = checks::build();
        for (n, kind, ok) in [
            (0, 0, false),
            (1, 1, true),
            (2, 2, true),
            (17, 3, false),
            (129, 4, true),
        ] {
            execute(&p, n, kind, ok);
        }
    });
}

#[cfg(feature = "proof")]
#[test]
fn prove_typed_logs_and_both_roots() {
    use rcs::{
        Verifier,
        verifier::{Profile, pack_wg2},
    };
    checks::generated(|| {
        let p = checks::build();
        let (w, st) = execute(&p, 2, 2, true);
        let key = Verifier::vspark(&p, Profile::default()).unwrap();
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        let proof = key.prove_owned(&st, &h, words).unwrap();
        key.verify(&st, &h, &proof).unwrap();
        for i in [4, 8, 12] {
            let mut bad = st.clone();
            bad.left[0][i] ^= 1;
            assert!(key.verify(&bad, &h, &proof).is_err());
        }
    });
}

mod headers;
#[path = "../../common/state.rs"]
mod state;

#[test]
fn execution_requests_match_sha256() {
    use sha2::{Digest, Sha256};
    checks::generated(|| {
        let p = checks::build();
        let data: Vec<_> = program::event_data()
            .into_iter()
            .flatten()
            .flat_map(u64::to_le_bytes)
            .collect();
        let payload = [
            &data[192..240],
            &data[288..320],
            &data[352..360],
            &data[416..512],
            &data[544..552],
        ]
        .concat();
        for (include, n, m, bad) in [
            (false, 0, 0, false),
            (true, 0, 0, false),
            (false, 55, 63, false),
            (false, 64, 0, false),
            (true, 76, 116, false),
            (true, 129, 54, false),
            (true, 0, 0, true),
        ] {
            let mut s = Coordinator::default();
            let id = witness::id!(program::requests);
            let args = [include as u64, n as u64, m as u64, bad as u64];
            let (rows, []) = witness::wg1_at::<0>(&mut s, id, &args);
            let mut all = Sha256::new();
            if include {
                all.update(Sha256::digest([&[0][..], &payload, &payload].concat()));
            }
            for (ty, len) in [(1, n), (2, m)] {
                if len != 0 {
                    all.update(Sha256::digest([&[ty][..], &data[7..7 + len]].concat()));
                }
            }
            let mut result = vec![0x1402];
            result.extend(number(&all.finalize()));
            let w = checks::write(&rows, 2);
            assert_eq!(
                checks::balanced(&p, &w, vec![result], vec![]),
                !bad,
                "{args:?}"
            );
        }
    });
}
