use evm::{
    Coordinator, Evm, Word, hints,
    trie::{Account, Proof},
};
use rcs::dsl::build::{BuiltProgram, U};
use sha3::{Digest, Keccak256};

fn valid(
    built: &BuiltProgram,
    result: &writer::Witness,
    [left, right]: [Vec<Vec<u64>>; 2],
) -> bool {
    super::checks::balanced(built, result, left, right)
}

fn pack(lanes: &[(usize, &[u64])]) -> Vec<u64> {
    let mut out = vec![0; lanes.iter().map(|l| l.0).sum::<usize>().div_ceil(64)];
    let mut j = 0;
    for &(bits, limbs) in lanes {
        for i in 0..bits {
            out[j / 64] |= (limbs[i / 64] >> (i % 64) & 1) << (j % 64);
            j += 1;
        }
    }
    out
}

// Direct helpers with authenticated arguments and results have one
// external call. All other rows, including Keccak and image closure,
// must balance internally.
pub(super) fn valid_call(
    built: &BuiltProgram,
    rows: &[witness::Instance],
    id: usize,
    args: &[u64],
    out: &[u64],
) -> bool {
    let body = &built.components[witness::component_index(id)];
    let signature = body.permutation[1].tuples.last().unwrap();
    let words = [&[Evm::CALL_TAG as u64, id as u64][..], args, out].concat();
    let mut rest = &words[..];
    let lanes: Vec<_> = signature
        .iter()
        .map(|lane| {
            let bits = lane.expression.bits();
            let (data, tail) = rest.split_at(bits.div_ceil(64));
            rest = tail;
            (bits, data)
        })
        .collect();
    assert!(rest.is_empty());
    valid(built, &super::write(rows), [vec![pack(&lanes)], vec![]])
}

fn hash(x: &[u8]) -> Vec<u8> {
    Keccak256::digest(x).to_vec()
}
fn word(x: &[u8]) -> Word {
    std::array::from_fn(|i| u64::from_be_bytes(x[24 - 8 * i..32 - 8 * i].try_into().unwrap()))
}
fn slot_path(i: u8) -> Vec<u8> {
    let mut key = [0; 32];
    key[31] = i;
    hash(&key)
}

fn account_node(storage: &[u8]) -> Vec<u8> {
    let path = hash(&[0; 20]);
    let code = hash(&[]);
    [
        &[0xf8, 106, 0xa1, 0x20][..],
        &path,
        &[0xb8, 70, 0xf8, 68, 0x80, 0x80, 0xa0],
        storage,
        &[0xa0],
        &code,
    ]
    .concat()
}

fn account_root(storage: &[u8]) -> Word {
    word(&hash(&account_node(storage)))
}

#[test]
fn paired_state_walk() {
    super::generated(check_state);
}

fn check_state() {
    let p = super::program();
    let address = U::from_words([0; 3]);
    let a = slot_path(0);
    let b = slot_path(93);
    let missing = 108;
    assert_eq!([a[0], b[0], slot_path(missing)[0]], [0x29, 0x26, 0x2b]);
    let digit = |k: &[u8]| (k[0] & 15) as usize;
    // The two occupied storage leaves share one nibble. Hand-encode the
    // exact RLP independently of the circuit, including the extension.
    let mut fields = vec![vec![0x80]; 17];
    for (path, val) in [(&a, 7), (&b, 9)] {
        let raw = [&[0xe2, 0xa0, 0x20][..], &path[1..], &[val]].concat();
        fields[digit(path)] = [vec![0xa0], hash(&raw)].concat();
    }
    let branch = hash(&[vec![0xf8, 81], fields.concat()].concat());
    let two = account_root(&hash(
        &[vec![0xe2, 0x10 | (a[0] >> 4), 0xa0], branch].concat(),
    ));
    let mut single = hash(&[&[0xe3, 0xa1, 0x20][..], &b, &[9]].concat());
    let one = account_root(&single);
    let sibling = |n| Proof::Sibling {
        path: word(&b),
        payload: vec![n],
    };
    let run = |old: u64, new: u64, pre: Word, post: Word, neighbor: Proof| {
        let mut s = Coordinator::default();
        let mut children = Box::<[Proof; 16]>::default();
        children[digit(&a)] = Proof::Storage {
            slot: [0; 4],
            initial: [old, 0, 0, 0],
        };
        children[digit(&b)] = neighbor;
        let index = [missing as u64, 0, 0, 0];
        children[digit(&slot_path(missing))] = Proof::Storage {
            slot: index,
            initial: [0; 4],
        };
        Proof::Account {
            address,
            initial: Some(Account {
                code_hash: word(&hash(&[])),
                ..Default::default()
            }),
            storage: Box::new(Proof::Split {
                path: word(&a),
                depth: 1,
                children,
            }),
        }
        .seed(&mut s);
        let id = witness::id!(program::state);
        let entry = pack(&[
            (8, &[Evm::CALL_TAG as u64]),
            (64, &[id as u64]),
            (256, &pre),
            (256, &post),
        ]);
        let mut sides = [vec![entry], vec![]];
        // Model the execution boundary, including a zero read and a write.
        let time = 1u64 << 40;
        hints::begin(&mut s, U::from_words([1]));
        let domain = U::from_words([0]);
        hints::read_slot(&mut s, domain, address, U::from_words(index), time + 1);
        let key = U::from_words([0; 4]);
        let value = U::from_words([new, 0, 0, 0]);
        hints::write_slot(&mut s, domain, address, key, time + 2, value);
        for (slot, t, x, y) in [(index, time + 1, 0, 0), ([0; 4], time + 2, old, new)] {
            let row = |at, v| {
                pack(&[
                    (8, &[8]),
                    (27, &[0]),
                    (160, &[0; 3]),
                    (256, &slot),
                    (64, &[at]),
                    (256, &[v, 0, 0, 0]),
                ])
            };
            sides[1].push(row(0, x));
            sides[0].push(row(t, y));
        }
        let (rows, _) = witness::wg1_at::<0>(&mut s, id, &[pre, post].concat());
        valid(&p, &super::write(&rows), sides)
    };
    assert!(run(7, 0, two, one, sibling(9)));
    assert!(run(0, 7, one, two, sibling(9)));
    assert!(run(7, 7, two, two, sibling(9)));
    assert!(!run(7, 0, two, two, sibling(9)));
    assert!(!run(7, 0, two, one, sibling(8)));
    // A forwarded root is still bound to its original depth.
    single.reverse();
    let hidden = Proof::Opaque {
        len: 32,
        bytes: word(&single),
    };
    assert!(!run(0, 0, one, one, hidden));
}

#[test]
fn reset_replaces_an_unopened_storage_root() {
    super::generated(check_reset);
}

fn check_reset() {
    let p = super::program();
    let address = U::from_words([0; 3]);
    let leaf = |v| hash(&[&[0xe3, 0xa1, 0x20][..], &slot_path(0), &[v]].concat());
    let old = leaf(7);
    let pre = account_root(&old);
    let cleared = account_root(&hash(&[0x80]));
    let written = account_root(&leaf(9));
    let unopened = || Proof::Opaque {
        len: 32,
        bytes: super::limbs(&old).try_into().unwrap(),
    };
    let run = |reset: bool, write: bool, post: Word, replacement: Proof| {
        let mut s = Coordinator::default();
        Proof::Account {
            address,
            initial: Some(Account {
                code_hash: word(&hash(&[])),
                ..Default::default()
            }),
            storage: Box::new(Proof::Reset {
                original: Box::new(unopened()),
                fresh: Box::new(replacement),
            }),
        }
        .seed(&mut s);
        let id = witness::id!(program::state);
        let entry = pack(&[
            (8, &[Evm::CALL_TAG as u64]),
            (64, &[id as u64]),
            (256, &pre),
            (256, &post),
        ]);
        let mut sides = [vec![entry], vec![]];
        hints::begin(&mut s, U::from_words([1]));
        let mut time = 1u64 << 40;
        let mut change = |domain, key, val| {
            time += 1;
            let index = [key, 0, 0, 0];
            hints::write_slot(
                &mut s,
                U::from_words([domain]),
                address,
                U::from_words(index),
                time,
                U::from_words([val, 0, 0, 0]),
            );
            let row = |at, v| {
                pack(&[
                    (8, &[8]),
                    (27, &[domain]),
                    (160, &[0; 3]),
                    (256, &index),
                    (64, &[at]),
                    (256, &[v, 0, 0, 0]),
                ])
            };
            sides[1].push(row(0, 0));
            sides[0].push(row(time, val));
        };
        if reset {
            change(1 << 24, 4, 1);
        }
        if write {
            change(2 << 24, 0, 9);
        }
        let (rows, _) = witness::wg1_at::<0>(&mut s, id, &[pre, post].concat());
        let w = super::write(&rows);
        #[cfg(feature = "proof")]
        if reset && write && post == written {
            prove_roots(&p, &w, sides.clone());
        }
        valid(&p, &w, sides)
    };
    let slot = || Proof::Fresh { slot: [0; 4] };
    assert!(run(false, false, pre, Proof::Empty));
    assert!(run(true, false, cleared, Proof::Empty));
    assert!(run(true, true, written, slot()));
    assert!(!run(true, false, pre, Proof::Empty));
    assert!(!run(true, true, cleared, slot()));
    assert!(!run(false, true, pre, slot()));
    assert!(!run(true, false, pre, unopened()));
}

#[cfg(feature = "proof")]
fn prove_roots(p: &BuiltProgram, w: &writer::Witness, sides: [Vec<Vec<u64>>; 2]) {
    use rcs::{Protocol, Statement, protocol::Profile};
    let key = Protocol::vspark(p, Profile::default()).unwrap();
    let [left, right] = sides;
    let mut st = Statement {
        counts: w.counts().unwrap(),
        left,
        right,
        log_inv_rate: 1,
    };
    let (h, words) = key.pack_wg2(w).unwrap();
    let proof = key.prove_owned(&st, &h, words).unwrap();
    key.verify(&st, &h, &proof).unwrap();
    // The public call includes both roots. Change one bit of the post-state root.
    st.left[0][5] ^= 1 << 8;
    assert!(key.verify(&st, &h, &proof).is_err());
}

#[test]
fn sparse_extension() {
    super::generated(check_sparse_extension);
}

fn check_sparse_extension() {
    use evm::block::{ExecutionWitness, Input};
    let p = super::program();
    let id = witness::id!(program::state);
    // An opaque hash alone cannot claim an extension endpoint. Check
    // the incoming prefix and the nonempty original path independently.
    let accepted = |prefix, start| {
        let mut s = Coordinator::default();
        Proof::Extension {
            path: [0, 0, 0, 2 << 60],
            end: 1,
            child: [7; 4],
        }
        .seed(&mut s);
        let args = [1, 0, 0, 0, 1, prefix, 0, 0, 0, start, 1];
        let (rows, _) = witness::wg1_at::<10>(&mut s, witness::id!(evm::trie::extension), &args);
        super::valid(&p, &super::write(&rows))
    };
    assert!(accepted(2, 0));
    assert!(!accepted(3, 0));
    assert!(!accepted(2, 1));
    let path = slot_path(1);
    let digit = usize::from(path[0] >> 4);
    assert_ne!(digit, 2);

    // The parent only supplies its state root here. The storage proof ends
    // at an extension whose branch is outside the requested path.
    let mut fields = vec![vec![0x80]; 17];
    for i in [6, 9] {
        fields[i] = [vec![0xa0], hash(&[i as u8])].concat();
    }
    let body = [vec![0xf8, 81], fields.concat()].concat();
    let child = hash(&body);
    let ext = |key: &[u8]| hash(&[key, &child].concat());
    for (prefix, retained) in [
        (vec![0xe2, 0x12, 0xa0], child.clone()),
        (vec![0xe4, 0x82, 0, 0x2b, 0xa0], ext(&[0xe2, 0x1b, 0xa0])),
    ] {
        let node = account_node(&ext(&prefix));
        let root = hash(&node);
        let pre = word(&root);
        let parent = [vec![0xe4, 0x80, 0x80, 0x80, 0xa0], root].concat();
        let leaf = [&[0xe2, 0xa0, 0x30 | (path[0] & 15)][..], &path[1..], &[7]].concat();
        let mut fields = vec![vec![0x80]; 17];
        fields[2] = [vec![0xa0], retained].concat();
        fields[digit] = [vec![0xa0], hash(&leaf)].concat();
        let post = account_root(&hash(&[vec![0xf8, 81], fields.concat()].concat()));
        let run = |expand, value, expected: Word| {
            let mut state = vec![node.clone(), [&prefix[..], &child].concat()];
            if expand {
                state.push(body.clone());
            }
            let (mut s, _) = Input {
                header: vec![],
                transactions: vec![],
                withdrawals: vec![0xc0],
                witness: ExecutionWitness {
                    headers: vec![parent.clone()],
                    state,
                    codes: vec![],
                },
            }
            .seed()
            .unwrap();
            hints::begin(&mut s, U::from_words([1]));
            let time = (1u64 << 40) + 1;
            let slot = [1, 0, 0, 0];
            let (_, old, ..) = hints::write_slot(
                &mut s,
                U::from_words([0]),
                U::from_words([0; 3]),
                U::from_words(slot),
                time,
                U::from_words([value, 0, 0, 0]),
            );
            assert_eq!(old.words(), [0; 4]);
            evm::trie::prepare_state(&mut s);
            let entry = pack(&[
                (8, &[Evm::CALL_TAG as u64]),
                (64, &[id as u64]),
                (256, &pre),
                (256, &expected),
            ]);
            let row = |t, v| {
                pack(&[
                    (8, &[8]),
                    (27, &[0]),
                    (160, &[0; 3]),
                    (256, &slot),
                    (64, &[t]),
                    (256, &[v, 0, 0, 0]),
                ])
            };
            let (rows, _) = witness::wg1_at::<0>(&mut s, id, &[pre, expected].concat());
            let w = super::write(&rows);
            let sides = [vec![entry, row(time, value)], vec![row(0, 0)]];
            #[cfg(feature = "proof")]
            if !expand && value == 7 && expected == post {
                prove_roots(&p, &w, sides.clone());
            }
            valid(&p, &w, sides)
        };
        for expanded in [false, true] {
            assert!(run(expanded, 0, pre));
            assert!(run(expanded, 7, post));
        }
        assert!(!run(false, 7, pre));
    }
}

// A sparse state split can have different occupancy on each side. The
// supplied branch decision must agree with the references on that side.
#[test]
fn merge_checks_arity_on_both_routes() {
    super::generated(|| {
        let p = super::program();
        let forward = witness::id!(evm::trie::forward);
        let branch = witness::id!(evm::trie::branch);
        for count in 0..=2 {
            // Empty prefix, depth and extension start, then 16 (hash, length) pairs.
            let mut args = [0u64; 6 + 16 * 5];
            let (children, _) = args[6..].as_chunks_mut::<5>();
            for (i, slot) in children.iter_mut().rev().take(count).enumerate() {
                slot[..4].copy_from_slice(&super::limbs(&hash(&[i as u8])));
                slot[4] = 32;
            }
            let last = children[15];
            for (id, expected) in [(forward, count < 2), (branch, count >= 2)] {
                let (rows, result) = witness::wg1_at::<5>(&mut Coordinator::default(), id, &args);
                assert_eq!(
                    valid_call(&p, &rows, id, &args, &result),
                    expected,
                    "count={count}, id={id}"
                );
                if id == forward && expected {
                    assert_eq!(result, last);
                }
            }
        }
    });
}

// Independently encode branches at rate boundaries. The final empty value
// and the list header both count toward the number of permutations.
#[test]
fn branch_rate_boundaries() {
    super::generated(|| {
        let p = super::program();
        let id = witness::id!(evm::trie::branch);
        let k = witness::component_index(witness::id!(rcs::dsl::build::custom::keccak));
        for (digests, inline) in [(3, 22), (7, 29), (12, 5), (16, 0)] {
            for delta in if inline == 0 { &[0][..] } else { &[-1, 0, 1] } {
                let mut args = [0u64; 86];
                let mut body = Vec::new();
                for i in 0..16 {
                    let field = if i < digests {
                        body.push(0xa0);
                        hash(&[i as u8])
                    } else if i == digests {
                        let n = (inline + delta) as u8;
                        let mut v = vec![0xc0 + n - 1, 0x20, 0x80 + n - 3];
                        v.resize(n as usize, 0xab);
                        v
                    } else {
                        body.push(0x80);
                        continue;
                    };
                    body.extend(&field);
                    let w = super::limbs(&field);
                    args[6 + 5 * i..][..w.len()].copy_from_slice(&w);
                    args[10 + 5 * i] = field.len() as u64;
                }
                body.push(0x80);
                let mut node = if body.len() < 256 {
                    vec![0xf8, body.len() as u8]
                } else {
                    vec![0xf9, (body.len() >> 8) as u8, body.len() as u8]
                };
                node.extend(body);
                for depth in [0, 1] {
                    args[0] = 11 * depth;
                    args[4] = depth;
                    let mut expected = hash(&node);
                    if depth == 1 {
                        expected = hash(&[vec![0xe2, 0x1b, 0xa0], expected].concat());
                    }
                    let (rows, result) =
                        witness::wg1_at::<5>(&mut Coordinator::default(), id, &args);
                    assert_eq!(result[..4], super::limbs(&expected));
                    assert_eq!(result[4], 32);
                    assert_eq!(
                        rows.iter().filter(|r| r.component == k).count(),
                        node.len() / 136 + 1 + depth as usize
                    );
                    assert!(valid_call(&p, &rows, id, &args, &result));
                }
            }
        }
    });
}
