#[path = "../../common/evm.rs"]
mod checks;
#[path = "../../common/envelope.rs"]
mod envelope;
#[path = "../../common/state.rs"]
mod state;
use alloy_primitives::{Address, B256, U256, keccak256};
use alloy_rlp::encode;
use alloy_trie::TrieAccount;
use envelope::{list, number, scalar, typed, word};
use evm::Coordinator;
use k256::ecdsa::SigningKey;
use rcs::{Statement, dsl::build::BuiltProgram};
use state::World;

const FUNDS: u64 = 10_000_000;
const LIMIT: u64 = 100_000;
const VALUE: u64 = 7;

fn addr(n: u64) -> Address {
    Address::from_word(B256::from(U256::from(n)))
}

fn sign(key: &SigningKey, kind: u8, mut fields: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let digest = keccak256(typed(kind, &fields));
    let (sig, parity) = key.sign_prehash_recoverable(digest.as_slice()).unwrap();
    fields.extend([
        encode(parity.to_byte()),
        scalar(&sig.r().to_bytes()),
        scalar(&sig.s().to_bytes()),
    ]);
    fields
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Transfer,
    Identity,
    Calldata,
    Nested,
    Revert,
    Fault,
    AuthorizedRevert,
    Create,
    Forbidden,
    Collision,
    Delegated,
    Blob,
}

fn execute(p: &BuiltProgram, case: Case) -> (writer::Witness, Statement) {
    use Case::*;
    let key = SigningKey::from_slice(&[0x37; 32]).unwrap();
    let pubkey = key.verifying_key().to_encoded_point(false);
    let sender = Address::from_word(keccak256(&pubkey.as_bytes()[1..]));
    let coinbase = addr(program::COINBASE);
    let delegate = addr(0x4545);
    let marker = [&[0xef, 1, 0][..], delegate.as_slice()].concat();
    let create = matches!(case, Create | Forbidden | Collision);
    let recipient = if create {
        Address::from_word(keccak256(list(&[encode(sender.as_slice()), encode(5u64)])))
    } else if case == Identity {
        addr(4)
    } else {
        addr(0x2794)
    };
    let kind = match case {
        AuthorizedRevert => 4,
        Blob => 3,
        _ => 2,
    };
    let data: &[u8] = match case {
        Identity => &[0x7b; 32],
        Calldata => &[0x7c, 0, 0x23],
        Create | Collision => &[0x60, 1, 0x5f, 0xf3],
        Forbidden => &[0x60, 0xef, 0x5f, 0x53, 0x60, 1, 0x5f, 0xf3],
        _ => &[],
    };
    let code: &[u8] = match case {
        Calldata => &[0x5f, 0x35, 0x5f, 0x52, 0x60, 32, 0x5f, 0xa0, 0],
        Nested => &[
            0x5f, 0x5f, 0x5f, 0x5f, 0x5f, 0x60, 4, 0x61, 0xff, 0xff, 0xf1, 0x50, 0,
        ],
        Revert => &[0x5f, 0x5f, 0xa0, 0x5f, 0x5f, 0xfd],
        Fault | Collision => &[0xfe],
        AuthorizedRevert => &[0x5f, 0x5f, 0xfd],
        Delegated => &marker,
        _ => &[],
    };
    let mut fields = vec![
        encode(1u64),
        encode(5u64),
        encode(3u64),
        encode(25u64),
        encode(LIMIT),
        encode(if create {
            &[][..]
        } else {
            recipient.as_slice()
        }),
        encode(VALUE),
        encode(data),
        list(&[]),
    ];
    if kind == 4 {
        let auth = sign(
            &key,
            5,
            vec![encode(1u64), encode(delegate.as_slice()), encode(6u64)],
        );
        fields.push(list(&[list(&auth)]));
    } else if kind == 3 {
        fields.extend([encode(10u64), list(&[encode([1u8; 32])])]);
    }
    let raw = typed(kind, &sign(&key, kind, fields));
    let mut before = World::new();
    let funded = TrieAccount {
        nonce: 5,
        balance: U256::from_limbs(word(FUNDS)),
        ..Default::default()
    };
    before.insert(sender, funded);
    if !code.is_empty() {
        before.insert(
            recipient,
            TrieAccount {
                nonce: 1,
                code_hash: keccak256(code),
                ..Default::default()
            },
        );
    }
    let delegated = [0x5f, 0x50, 0];
    if case == Delegated {
        before.insert(
            delegate,
            TrieAccount {
                nonce: 1,
                code_hash: keccak256(delegated),
                ..Default::default()
            },
        );
    }

    let mut state = Coordinator::default();
    state::opening(&before, [recipient, coinbase, addr(4)]).seed(&mut state);
    state.supply_input(raw.clone());
    if !code.is_empty() && !create {
        state.supply_code(number(keccak256(code).as_slice()), code.to_vec());
    }
    if case == Delegated {
        state.supply_code(number(keccak256(delegated).as_slice()), delegated.to_vec());
    }
    let (rows, []) = witness::wg1(&mut state, &[1]);
    let w = checks::write(&rows, 2);

    // Independent charges include the calldata floor, warm precompile,
    // init-code metering and capped authorization credit as appropriate.
    let used = match case {
        Transfer | Blob => 21000,
        Identity => 21000 + 32 * 40,
        Calldata => 21000 + 9 * 4 + 649,
        Nested => 21000 + 5 * 2 + 2 * 3 + 100 + 15 + 2,
        Revert => 21000 + 4 * 2 + 375,
        Fault | Forbidden | Collision => LIMIT,
        AuthorizedRevert => 46004 - 46004 / 5,
        Create => 53000 + 16 * 4 + 2 + 8 + 200,
        Delegated => 21000 + 4,
    };
    let ok = !matches!(
        case,
        Revert | Fault | AuthorizedRevert | Forbidden | Collision
    );
    let blobs = if case == Blob { 1 << 17 } else { 0 };
    let mut after = before.clone();
    let from = after.get_mut(&sender).unwrap();
    from.nonce += 1;
    from.balance -= U256::from(5 * used + VALUE * u64::from(ok) + 3 * blobs);
    if case == AuthorizedRevert {
        from.nonce += 1;
        from.code_hash = keccak256(&marker);
    }
    after.entry(coinbase).or_default().balance = U256::from(used * 3);
    if ok {
        let to = after.entry(recipient).or_default();
        to.balance += U256::from(VALUE);
        if create {
            to.nonce = 1;
            to.code_hash = keccak256([0u8]);
        }
    }
    let mut public = vec![0x1300];
    public.extend(number(keccak256(&raw).as_slice()));
    public.extend([
        u64::from(kind),
        u64::from(ok),
        used,
        blobs,
        u64::from(case == Calldata),
    ]);
    public.extend(state::root(&before));
    public.extend(state::root(&after));
    let st = Statement {
        counts: w.components.iter().map(|c| c.count as u32).collect(),
        left: vec![public],
        right: vec![],
        log_inv_rate: 1,
    };
    assert!(checks::balanced(p, &w, st.left.clone(), vec![]), "{case:?}");
    (w, st)
}

#[test]
fn execute_and_settle() {
    use Case::*;
    checks::generated(|| {
        let p = checks::build();
        for case in [
            Transfer,
            Identity,
            Calldata,
            Nested,
            Revert,
            Fault,
            AuthorizedRevert,
            Create,
            Forbidden,
            Collision,
            Delegated,
            Blob,
        ] {
            execute(&p, case);
        }
    });
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_raw_input_status_gas_and_both_roots() {
    use rcs::{
        Verifier,
        verifier::{Profile, pack_wg2},
    };
    checks::generated(|| {
        let p = checks::build();
        let (w, st) = execute(&p, Case::Revert);
        let key = Verifier::vspark(&p, Profile::default()).unwrap();
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        let proof = key.prove_owned(&st, &h, words).unwrap();
        key.verify(&st, &h, &proof).unwrap();
        for i in [1, 6, 7, 10, 14] {
            let mut bad = st.clone();
            bad.left[0][i] ^= 1;
            assert!(key.verify(&bad, &h, &proof).is_err());
        }
    });
}
