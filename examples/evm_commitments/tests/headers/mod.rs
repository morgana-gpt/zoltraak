use super::*;
use alloy_trie::{EMPTY_ROOT_HASH, TrieAccount};
use evm::block::fees::{BPO1, BPO2, OSAKA};

struct Block {
    parent: B256,
    number: u64,
    time: u64,
    state: evm::Word,
    used: u64,
    base: u64,
    blobs: u64,
    excess: u64,
    withdrawals: B256,
}
impl Block {
    fn encode(&self) -> Vec<u8> {
        let root = U256::from_limbs(self.state).to_be_bytes::<32>();
        list(&[
            encode(self.parent.as_slice()),
            encode(keccak256([0xc0]).as_slice()),
            encode([0u8; 20]),
            encode(root),
            encode(EMPTY_ROOT_HASH.as_slice()),
            encode(EMPTY_ROOT_HASH.as_slice()),
            encode([0u8; 256].as_slice()),
            encode(0u64),
            encode(self.number),
            encode(60_000_000u64),
            encode(self.used),
            encode(self.time),
            encode([0x55u8; 32]),
            encode([1u8; 32]),
            encode([0u8; 8]),
            encode(self.base),
            encode(self.withdrawals.as_slice()),
            encode(self.blobs),
            encode(self.excess),
            encode([3u8; 32]),
            encode([4u8; 32]),
        ])
    }
}

fn blob_price(excess: u64, factor: u64) -> u64 {
    let mut term = factor as u128;
    let mut sum = 0;
    let mut i = 1;
    while term != 0 {
        sum += term;
        term = term * u128::from(excess) / (i * u128::from(factor));
        i += 1;
    }
    (sum / u128::from(factor)).try_into().unwrap()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    Normal,
    Fee,
    Price,
    History,
    PostState,
    Withdrawal,
}

fn execute_headers(p: &BuiltProgram, time: u64, used: u64, blobs: u64, excess: u64, case: Case) {
    let (target, maximum, factor) = match time {
        ..BPO1 => (6, 9, 5007716),
        BPO1..BPO2 => (10, 15, 8346193),
        _ => (14, 21, 11684671),
    };
    let addr = Address::repeat_byte(0x5a);
    let mut before = state::World::new();
    before.insert(
        addr,
        TrieAccount {
            nonce: 3,
            balance: U256::from(11),
            ..Default::default()
        },
    );
    let mut after = before.clone();
    let mut records = Vec::new();
    for (i, (to, amount)) in [(addr, 7u64), (Address::ZERO, 42), (addr, 20)]
        .into_iter()
        .enumerate()
    {
        records.push(list(&[
            encode(3450 + i),
            encode(22 + i),
            encode(to.as_slice()),
            encode(amount),
        ]));
        after.entry(to).or_default().balance += U256::from(amount * 1_000_000_000);
    }
    let mut s = Coordinator::default();
    state::opening(&before, [Address::ZERO]).seed(&mut s);
    let ancestor = list(&[encode([9u8; 32]), encode(100u64)]);
    let history = keccak256(&ancestor);
    let parent = Block {
        parent: history,
        number: 101,
        time: time - 12,
        state: state::root(&before),
        used,
        base: 100,
        blobs: blobs << 17,
        excess,
        withdrawals: EMPTY_ROOT_HASH,
    };
    let fee = match used.cmp(&30_000_000) {
        std::cmp::Ordering::Greater => 100 + (100 * (used - 30_000_000) / 30_000_000 / 8).max(1),
        _ => 100 - 100 * (30_000_000 - used) / 30_000_000 / 8,
    };
    let mut next = if parent.excess + parent.blobs < target << 17 {
        0
    } else if parent.base > 16 * blob_price(excess, factor) {
        excess + parent.blobs / 3
    } else {
        excess + parent.blobs - (target << 17)
    };
    if case == Case::Price {
        next += 1;
    }
    let parent = parent.encode();
    let child = Block {
        parent: keccak256(&parent),
        number: 102,
        time,
        state: if case == Case::PostState {
            state::root(&before)
        } else {
            state::root(&after)
        },
        used: 0,
        base: fee + u64::from(case == Case::Fee),
        blobs: 0,
        excess: next,
        withdrawals: if case == Case::Withdrawal {
            EMPTY_ROOT_HASH
        } else {
            ordered_trie_root_encoded(&records)
        },
    }
    .encode();
    let size = list(&[child.clone(), list(&[]), list(&[]), list(&records)]).len();
    let mut expected = vec![0x1401];
    expected.extend(number(keccak256(&parent).as_slice()));
    expected.extend(number(keccak256(&child).as_slice()));
    expected.extend(number(history.as_slice()));
    expected.extend([size as u64, maximum << 17]);
    expected.extend(word(blob_price(next, factor)));
    let mut ancestor = ancestor;
    if case == Case::History {
        *ancestor.last_mut().unwrap() ^= 1;
    }
    for bytes in [child, parent, ancestor, list(&records)] {
        s.supply_input(bytes);
    }
    let (rows, []) = witness::wg1_at::<0>(&mut s, witness::id!(program::headers), &[3]);
    let w = checks::write(&rows, 2);
    assert_eq!(
        checks::balanced(p, &w, vec![expected], vec![]),
        case == Case::Normal,
        "{case:?} at {time}"
    );
}

#[test]
fn header_fees_ancestors_and_withdrawals() {
    checks::generated(|| {
        let p = checks::build();
        for (time, used, blobs, excess) in [
            (OSAKA, 0, 0, 0),
            (BPO1 - 1, 30_000_001, 9, 0),
            (BPO1, 30_000_000, 8, 35_000_000),
            (BPO2 - 1, 50_000_000, 14, 7_000_000),
            (BPO2, 60_000_000, 15, 35_000_000),
        ] {
            execute_headers(&p, time, used, blobs, excess, Case::Normal);
        }
        for case in [
            Case::Fee,
            Case::Price,
            Case::History,
            Case::PostState,
            Case::Withdrawal,
        ] {
            execute_headers(&p, BPO1, 60_000_000, 9, 6_000_000, case);
        }
    });
}
