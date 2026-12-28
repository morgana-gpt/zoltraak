//! Build the paired state walk for small test worlds. Alloy independently
//! computes each root from its occupied leaves.
use crate::envelope::number;
use alloy_primitives::{Address, keccak256};
use alloy_trie::TrieAccount;
use evm::{
    Word,
    trie::{Account, Proof},
};
use rcs::dsl::build::U;

pub type World = std::collections::BTreeMap<Address, TrieAccount>;
pub fn root(world: &World) -> Word {
    let digest = alloy_trie::root::state_root_ref_unhashed(world);
    number(digest.as_slice())
}

struct Entry {
    path: [u8; 32],
    proof: Proof,
}

impl Entry {
    fn digit(&self, depth: usize) -> usize {
        (self.path[depth / 2] >> (4 - 4 * (depth % 2)) & 15) as usize
    }
}

fn branch(mut entries: Vec<Entry>, mut depth: usize) -> Proof {
    if entries.len() < 2 {
        return entries.pop().map(|e| e.proof).unwrap_or_default();
    }
    while entries
        .iter()
        .all(|e| e.digit(depth) == entries[0].digit(depth))
    {
        depth += 1;
    }
    let path = number(&entries[0].path);
    let mut groups: [Vec<Entry>; 16] = Default::default();
    for e in entries {
        groups[e.digit(depth)].push(e);
    }
    let children = Box::new(groups.map(|g| branch(g, depth + 1)));
    Proof::Split {
        path,
        depth: depth as u8,
        children,
    }
}

pub fn opening(world: &World, touched: impl IntoIterator<Item = Address>) -> Proof {
    let mut keys: Vec<_> = world.keys().copied().chain(touched).collect();
    keys.sort_unstable();
    keys.dedup();
    let entries = keys
        .into_iter()
        .map(|address| {
            let initial = world.get(&address).map(|a| {
                assert_eq!(a.storage_root, alloy_trie::EMPTY_ROOT_HASH);
                Account {
                    nonce: a.nonce,
                    balance: a.balance.into_limbs(),
                    code_hash: number(a.code_hash.as_slice()),
                }
            });
            let path = keccak256(address).0;
            let addr = number(address.as_slice());
            let address = U::from_words([addr[0], addr[1], addr[2]]);
            Entry {
                path,
                proof: Proof::Account {
                    address,
                    initial,
                    storage: Box::default(),
                },
            }
        })
        .collect();
    branch(entries, 0)
}
