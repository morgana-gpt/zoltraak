use evm::{
    Coordinator, Evm, Word, hints,
    trie::{Account, Proof},
};
use rcs::dsl::build::{BuiltProgram, CustomComponent, U, custom::evaluate_keccak};
use sha3::{Digest, Keccak256};

// The WG2 side is bit-tight, including between tuples. Extract exactly one
// tuple even when both ends share words with neighboring slots.
fn slot(image: &[u64], start: usize, bits: usize) -> Vec<u64> {
    let mut words = vec![0; bits.div_ceil(64)];
    for i in 0..bits {
        let pos = start + i;
        words[i / 64] |= ((image[pos / 64] >> (pos % 64)) & 1) << (i % 64);
    }
    words
}

fn valid(built: &BuiltProgram, result: &writer::Witness, mut sides: [Vec<Vec<u64>>; 2]) -> bool {
    for (id, range) in result.components.iter().enumerate() {
        let component = &built.components[id];
        for i in 0..range.count {
            let start = range.base.witness + i * range.stride.witness;
            let w = &result.images.witness[start..start + range.stride.witness];
            if component.custom() == Some(CustomComponent::Keccak) {
                let (output, input) = w.split_at(25);
                let expected = evaluate_keccak(&mut (), U::from_words(input.try_into().unwrap()));
                if expected.words() != output {
                    return false;
                }
                sides[1].push([&[0, id as u64][..], input, output].concat());
                continue;
            }
            if !component.satisfies(w) {
                return false;
            }
            for (side, tuples) in sides.iter_mut().enumerate() {
                let data = result.permutation_instance(id, i, side);
                let mut offset = 0;
                for &bits in writer::TUPLE_BITS[id][side] {
                    tuples.push(slot(data, offset, bits));
                    offset += bits;
                }
            }
        }
    }
    // Removing high zero words is equivalent to extending both sides to
    // the same width. Keep multiplicities, including all-zero tuples.
    for side in &mut sides {
        for tuple in &mut *side {
            while tuple.last() == Some(&0) {
                tuple.pop();
            }
        }
        side.sort_unstable();
    }
    sides[0] == sides[1]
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
pub(super) fn checked_call(
    built: &BuiltProgram,
    rows: &[witness::Instance],
    id: usize,
    args: &[u64],
    out: &[u64],
) {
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
    assert!(valid(
        built,
        &super::write(rows),
        [vec![pack(&lanes)], vec![]]
    ));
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

fn account_root(storage: &[u8]) -> Word {
    let path = hash(&[0; 20]);
    let code = hash(&[]);
    let node = [
        &[0xf8, 106, 0xa1, 0x20][..],
        &path,
        &[0xb8, 70, 0xf8, 68, 0x80, 0x80, 0xa0],
        storage,
        &[0xa0],
        &code,
    ]
    .concat();
    word(&hash(&node))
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
                    (26, &[0]),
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
                    (26, &[domain]),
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
            use rcs::{
                Statement, Verifier,
                verifier::{Profile, pack_wg2},
            };
            let key = Verifier::vspark(&p, Profile::default()).unwrap();
            let [left, right] = sides.clone();
            let mut st = Statement {
                counts: w.components.iter().map(|r| r.count as u32).collect(),
                left,
                right,
                log_inv_rate: 1,
            };
            let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
            let proof = key.prove_owned(&st, &h, words).unwrap();
            key.verify(&st, &h, &proof).unwrap();
            // The public call includes both roots. Change one bit of the post-state root.
            st.left[0][5] ^= 1 << 8;
            assert!(key.verify(&st, &h, &proof).is_err());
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
