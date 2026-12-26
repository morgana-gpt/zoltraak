//! WG1 adapter for a set of RLP node preimages. Load a key on its first
//! access. At settlement, merge the revealed keys with frozen subtrees and
//! feed the same paired trie walk as a structured opening. The circuit
//! authenticates both roots and every access, independently of this index.
use super::{Account, Proof};
use crate::{
    Coordinator, Word,
    backend::{Cell, Key},
    storage::{ACCOUNT_DOMAIN, FRESH_DOMAIN},
};
use alloy_rlp::{Header, PayloadView};
use rcs::dsl::build::U;
use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

type Hash = [u8; 32];
type Path = [u8; 64];
type Slots = HashMap<Key, Cell>;
type Nodes = HashMap<Hash, Vec<u8>>;

static EMPTY_ROOT: LazyLock<Hash> = LazyLock::new(|| keccak256::hash(&[0x80]));

fn bytes(mut raw: &[u8]) -> &[u8] {
    let data = Header::decode_bytes(&mut raw, false).expect("invalid RLP bytes");
    assert!(raw.is_empty());
    data
}
fn list(mut raw: &[u8]) -> Vec<&[u8]> {
    let PayloadView::List(items) = Header::decode_raw(&mut raw).expect("invalid RLP node") else {
        panic!("expected RLP list")
    };
    assert!(raw.is_empty());
    items
}
pub(crate) fn word(data: &[u8]) -> Word {
    let mut result = [0; 4];
    for (i, &x) in data.iter().rev().enumerate() {
        result[i / 8] |= u64::from(x) << (8 * (i % 8));
    }
    result
}
fn nibbles(hash: Hash) -> Path {
    std::array::from_fn(|i| (hash[i / 2] >> (4 - 4 * (i % 2))) & 15)
}
fn path_word(p: Path) -> Word {
    let h: Hash = std::array::from_fn(|i| p[2 * i] << 4 | p[2 * i + 1]);
    word(&h)
}
fn account_path(address: [u64; 3]) -> Path {
    let [a, b, c] = address;
    let data = [
        (c as u32).to_be_bytes().as_slice(),
        &b.to_be_bytes(),
        &a.to_be_bytes(),
    ]
    .concat();
    nibbles(keccak256::hash(&data))
}
fn storage_path(key: Word) -> Path {
    let bytes: Hash = std::array::from_fn(|i| key[3 - i / 8].to_be_bytes()[i % 8]);
    nibbles(keccak256::hash(&bytes))
}

#[derive(Copy, Clone)]
enum Link<'a> {
    Empty,
    Digest(Hash),
    Inline(&'a [u8]),
}
impl<'a> Link<'a> {
    fn root(hash: Hash) -> Self {
        if hash == *EMPTY_ROOT {
            Self::Empty
        } else {
            Self::Digest(hash)
        }
    }
    fn read(encoded: &'a [u8]) -> Self {
        match encoded {
            [0x80] => Self::Empty,
            [0xa0, hash @ ..] => Self::Digest(hash.try_into().unwrap()),
            [0xc0..=0xff, ..] if encoded.len() < 32 => Self::Inline(encoded),
            _ => panic!("invalid trie reference"),
        }
    }
    fn opaque(self) -> Proof {
        let raw = match &self {
            Self::Empty => return Proof::Empty,
            Self::Digest(h) => h.as_slice(),
            Self::Inline(v) => *v,
        };
        Proof::Opaque {
            len: raw.len() as u8,
            bytes: serialized(raw),
        }
    }
    fn decode(self, nodes: &'a Nodes, mut path: Path, at: usize) -> Node<'a> {
        let data = match self {
            Self::Empty => return Node::Empty,
            Self::Inline(v) => v,
            Self::Digest(h) => nodes.get(&h).expect("missing witness node"),
        };
        let cells = list(data);
        match cells.as_slice() {
            [key, value] => {
                let key = bytes(key);
                let tag = key[0] >> 4;
                assert!(tag < 4 && (tag & 1 != 0 || key[0] & 15 == 0));
                let start = 2 - (tag & 1) as usize;
                let end = at + 2 * key.len() - start;
                for (dst, i) in path[at..end].iter_mut().zip(start..2 * key.len()) {
                    *dst = (key[i / 2] >> (4 - 4 * (i % 2))) & 15;
                }
                if tag & 2 != 0 {
                    assert_eq!(end, 64);
                    Node::Leaf(path, bytes(value))
                } else {
                    assert!(at < end && end < 64);
                    Node::Extension(path, end, Self::read(value))
                }
            }
            fields if fields.len() == 17 => {
                assert!(at < 64 && fields[16] == [0x80]);
                Node::Branch(cells)
            }
            _ => panic!("invalid trie arity"),
        }
    }
}
enum Node<'a> {
    Empty,
    Leaf(Path, &'a [u8]),
    Extension(Path, usize, Link<'a>),
    Branch(Vec<&'a [u8]>),
}

fn lookup(nodes: &Nodes, root: Hash, key: Path) -> Option<&[u8]> {
    let mut link = Link::root(root);
    let mut at = 0;
    loop {
        match link.decode(nodes, key, at) {
            Node::Empty => return None,
            Node::Leaf(path, value) => return (key == path).then_some(value),
            Node::Extension(path, end, next) => {
                if path != key {
                    return None;
                }
                at = end;
                link = next;
            }
            Node::Branch(children) => {
                link = Link::read(children[key[at] as usize]);
                at += 1;
            }
        }
    }
}

struct Opened {
    initial: Option<Account>,
    storage: Hash,
    slots: BTreeMap<Path, Proof>,
    fresh: BTreeMap<Path, Proof>,
}

impl Opened {
    fn new(data: Option<&[u8]>) -> Self {
        let mut storage = *EMPTY_ROOT;
        let initial = data.map(|rlp| {
            let fields = list(rlp);
            assert_eq!(fields.len(), 4);
            storage = bytes(fields[2]).try_into().unwrap();
            Account {
                nonce: alloy_rlp::decode_exact(fields[0]).unwrap(),
                balance: word(bytes(fields[1])),
                code_hash: word(bytes(fields[3])),
            }
        });
        Self {
            initial,
            storage,
            slots: BTreeMap::new(),
            fresh: BTreeMap::new(),
        }
    }
}

pub(crate) struct Witness {
    root: Hash,
    nodes: Nodes,
    accounts: HashMap<[u64; 3], Opened>,
}

impl Witness {
    pub(crate) fn new(root: Hash, preimages: Vec<Vec<u8>>) -> Self {
        let nodes = preimages
            .into_iter()
            .map(|data| (keccak256::hash(&data), data))
            .collect();
        Self {
            root,
            nodes,
            accounts: HashMap::new(),
        }
    }

    pub(crate) fn open(&mut self, key: Key, cells: &mut Slots) {
        let address = key.account;
        let owner = self.accounts.entry(address).or_insert_with(|| {
            let record = Opened::new(lookup(&self.nodes, self.root, account_path(address)));
            let fields = record
                .initial
                .unwrap_or_default()
                .fields(record.initial.is_some());
            for (i, word) in fields.into_iter().chain([[0; 4]]).enumerate() {
                let field = Key {
                    account: address,
                    domain: ACCOUNT_DOMAIN,
                    slot: [i as u64, 0, 0, 0],
                };
                assert!(cells.insert(field, Cell { time: 0, word }).is_none());
            }
            record
        });
        if key.domain == ACCOUNT_DOMAIN {
            return;
        }
        let slot = key.slot;
        let path = storage_path(slot);
        let value = match key.domain {
            0 => {
                let initial =
                    lookup(&self.nodes, owner.storage, path).map_or([0; 4], |v| word(bytes(v)));
                owner.slots.insert(path, Proof::Storage { slot, initial });
                initial
            }
            FRESH_DOMAIN => {
                owner.fresh.insert(path, Proof::Fresh { slot });
                [0; 4]
            }
            _ => panic!("unknown persistent table"),
        };
        assert!(
            cells
                .insert(
                    key,
                    Cell {
                        time: 0,
                        word: value
                    }
                )
                .is_none()
        );
    }

    pub(crate) fn finish(self, state: &Coordinator) -> Proof {
        let mut leaves = BTreeMap::new();
        for (owner, opened) in self.accounts {
            let address = U::from_words(owner);
            let build = |root, leaves| assemble(&self.nodes, root, leaves, state, address);
            let original = build(opened.storage, opened.slots);
            let storage = if opened.fresh.is_empty() {
                original
            } else {
                let fresh = build(*EMPTY_ROOT, opened.fresh);
                Proof::Reset {
                    original: Box::new(original),
                    fresh: Box::new(fresh),
                }
            };
            leaves.insert(
                account_path(owner),
                Proof::Account {
                    address,
                    initial: opened.initial,
                    storage: Box::new(storage),
                },
            );
        }
        assemble(&self.nodes, self.root, leaves, state, U::from_words([0; 3]))
    }
}

// A frozen subtree is already encoded at a particular depth. If an
// insertion or deletion moves it, expose its top node so the paired walk
// can recompute its compact path. Deeper children keep their original refs.
struct Entry<'a> {
    path: Path,
    present: [bool; 2],
    value: Value<'a>,
}
enum Value<'a> {
    Known(Proof),
    Frozen(usize, Link<'a>),
}

fn serialized(raw: &[u8]) -> Word {
    let mut bytes = [0; 4];
    for (i, &x) in raw.iter().enumerate() {
        bytes[i / 8] |= u64::from(x) << (8 * (i % 8));
    }
    bytes
}

fn extension(p: Path, end: usize, child: Hash) -> Proof {
    Proof::Extension {
        path: path_word(p),
        end: end as u8,
        child: serialized(&child),
    }
}

fn sibling(nodes: &Nodes, link: Link<'_>, path: Path, at: usize) -> Proof {
    match link.decode(nodes, path, at) {
        Node::Empty => Proof::Empty,
        Node::Leaf(key, value) => Proof::Sibling {
            path: path_word(key),
            payload: value.to_vec(),
        },
        Node::Extension(p, end, Link::Digest(hash)) => extension(p, end, hash),
        Node::Extension(p, end, next) => sibling(nodes, next, p, end),
        Node::Branch(children) => Proof::Split {
            path: path_word(path),
            depth: at as u8,
            children: Box::new(std::array::from_fn(|i| Link::read(children[i]).opaque())),
        },
    }
}

fn collect<'a>(
    nodes: &'a Nodes,
    link: Link<'a>,
    mut prefix: Path,
    at: usize,
    keys: &[Path],
    emit: &mut impl FnMut(Entry<'a>),
) {
    if matches!(link, Link::Empty) {
        return;
    }
    if keys.is_empty() {
        emit(Entry {
            path: prefix,
            present: [true; 2],
            value: Value::Frozen(at, link),
        });
        return;
    }
    match link.decode(nodes, prefix, at) {
        Node::Empty => (),
        Node::Leaf(path, v) => {
            if keys.binary_search(&path).is_err() {
                let proof = Proof::Sibling {
                    path: path_word(path),
                    payload: v.to_vec(),
                };
                emit(Entry {
                    path,
                    present: [true; 2],
                    value: Value::Known(proof),
                });
            }
        }
        Node::Extension(p, end, child) => {
            let lo = keys.partition_point(|k| k[..end] < p[..end]);
            let hi = keys.partition_point(|k| k[..end] <= p[..end]);
            // The extension itself authenticates the endpoint. Keep that
            // information even when no requested key reaches its child.
            if let (true, Link::Digest(hash)) = (lo == hi, child) {
                emit(Entry {
                    path: p,
                    present: [true; 2],
                    value: Value::Known(extension(p, end, hash)),
                });
            } else {
                collect(nodes, child, p, end, &keys[lo..hi], emit);
            }
        }
        Node::Branch(children) => {
            let mut rest = keys;
            for (i, child) in children.into_iter().take(16).map(Link::read).enumerate() {
                prefix[at] = i as u8;
                let n = rest.partition_point(|k| k[at] == i as u8);
                collect(nodes, child, prefix, at + 1, &rest[..n], emit);
                rest = &rest[n..];
            }
        }
    }
}

fn merge(nodes: &Nodes, entries: &mut [Entry<'_>], start: [usize; 2]) -> Proof {
    if entries.is_empty() {
        return Proof::Empty;
    }
    if let [entry] = entries {
        return match &mut entry.value {
            Value::Known(proof) => std::mem::take(proof),
            Value::Frozen(at, link) if [*at; 2] == start => link.opaque(),
            Value::Frozen(at, link) => sibling(nodes, *link, entry.path, *at),
        };
    }
    let first = entries[0].path;
    let last = entries.last().unwrap().path;
    let depth = (0..64)
        .find(|&i| first[i] != last[i])
        .expect("duplicate trie key");
    // Sorted paths with the same next nibble are contiguous. Count each
    // range without allocating a child vector or moving the proofs again.
    let mut sizes = [0usize; 16];
    let mut mask = [0u16; 2];
    for item in entries.iter() {
        let digit = item.path[depth] as usize;
        for (m, on) in mask.iter_mut().zip(item.present) {
            if on {
                *m |= 1 << digit
            }
        }
        sizes[digit] += 1;
    }
    let next = std::array::from_fn(|i| {
        if mask[i].count_ones() > 1 {
            depth + 1
        } else {
            start[i]
        }
    });
    let mut end = 0;
    let children = sizes.map(|size| {
        let begin = end;
        end += size;
        merge(nodes, &mut entries[begin..end], next)
    });
    Proof::Split {
        path: path_word(first),
        depth: depth as u8,
        children: Box::new(children),
    }
}

fn assemble(
    nodes: &Nodes,
    root: Hash,
    leaves: BTreeMap<Path, Proof>,
    state: &Coordinator,
    owner: crate::Address,
) -> Proof {
    let root = Link::root(root);
    if leaves.is_empty() {
        return root.opaque();
    }
    let paths = match root {
        Link::Empty => Vec::new(),
        _ => leaves.keys().copied().collect(),
    };
    let mut entries = Vec::with_capacity(leaves.len());
    let mut known = leaves
        .into_iter()
        .map(|(path, proof)| Entry {
            path,
            present: proof.occupied(state, owner),
            value: Value::Known(proof),
        })
        .peekable();
    // collect visits disjoint prefixes in nibble order. Interleave the
    // sorted map here so we never sort the combined proof entries.
    collect(nodes, root, [0; 64], 0, &paths, &mut |sibling| {
        while known.peek().is_some_and(|leaf| leaf.path < sibling.path) {
            entries.push(known.next().unwrap());
        }
        entries.push(sibling);
    });
    entries.extend(known);
    debug_assert!(entries.windows(2).all(|pair| pair[0].path < pair[1].path));
    merge(nodes, &mut entries, [0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trie::proof;

    #[test]
    fn untouched_roots_do_not_need_a_preimage() {
        let mut state = Coordinator::default();
        for (root, len) in [(*EMPTY_ROOT, 0), ([42; 32], 32)] {
            let proof = assemble(
                &Nodes::new(),
                root,
                BTreeMap::new(),
                &state,
                U::from_words([0; 3]),
            );
            state.trie.push(proof);
            let (actual, data) = proof::kept(&mut state);
            assert_eq!(actual.words(), [len]);
            assert_eq!(
                data.words(),
                if len == 0 { [0; 4] } else { serialized(&root) }
            );
        }
    }

    #[test]
    fn interleaves_first_middle_and_last_insertions_with_frozen_children() {
        let owner = U::from_words([0; 3]);
        let mut state = Coordinator::default();
        let mut leaves = BTreeMap::new();
        let mut branch = vec![0xf8, 17 + 4 * 32];
        for digit in 0..16u8 {
            if matches!(digit, 1 | 3 | 9 | 14) {
                branch.push(0xa0);
                branch.extend([digit; 32]);
            } else {
                branch.push(0x80);
                if matches!(digit, 0 | 2 | 7 | 10 | 15) {
                    let slot = [u64::from(digit), 0, 0, 0];
                    let key = Key {
                        account: owner.words(),
                        domain: 0,
                        slot,
                    };
                    state.slots.insert(
                        key,
                        Cell {
                            time: 1,
                            word: [1; 4],
                        },
                    );
                    leaves.insert(
                        [digit; 64],
                        Proof::Storage {
                            slot,
                            initial: [0; 4],
                        },
                    );
                }
            }
        }
        branch.push(0x80);
        let root = keccak256::hash(&branch);
        let nodes = Nodes::from([(root, branch)]);
        let proof = assemble(&nodes, root, leaves, &state, owner);
        state.trie.push(proof);
        let (path, depth, old, new) = proof::fork(&mut state, owner);
        assert_eq!(path.words(), [0; 4]);
        assert_eq!([depth.words(), old.words(), new.words()], [[0], [1], [1]]);
        for digit in 0..16u8 {
            match digit {
                1 | 3 | 9 | 14 => {
                    let (len, data) = proof::kept(&mut state);
                    assert_eq!(len.words(), [32]);
                    assert_eq!(data.words(), serialized(&[digit; 32]));
                }
                0 | 2 | 7 | 10 | 15 => {
                    assert_eq!(
                        proof::slot(&mut state).0.words(),
                        [u64::from(digit), 0, 0, 0]
                    );
                }
                _ => assert_eq!(proof::kept(&mut state).0.words(), [0]),
            }
        }
        assert!(state.trie.is_empty());
    }

    #[test]
    fn mixed_insert_and_delete_decide_each_side_independently() {
        let owner = U::from_words([0; 3]);
        let word = |n| [n, 0, 0, 0];
        for old in 0..=1 {
            for new in 0..=1 {
                let mut state = Coordinator::default();
                // Child zero has one deletion and one insertion deep below
                // the split. Child fifteen decides each root side separately.
                let mut entries = [(0, 0, 1, 0), (0, 15, 0, 1), (15, 0, old, new)]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (outer, inner, before, after))| {
                        let mut path = [7; 64];
                        path[2] = outer;
                        path[47] = inner;
                        let slot = word(i as u64);
                        let key = Key {
                            domain: 0,
                            account: owner.words(),
                            slot,
                        };
                        state.slots.insert(
                            key,
                            Cell {
                                time: 9,
                                word: word(after),
                            },
                        );
                        Entry {
                            path,
                            present: [before != 0, after != 0],
                            value: Value::Known(Proof::Storage {
                                slot,
                                initial: word(before),
                            }),
                        }
                    })
                    .collect::<Vec<_>>();
                let first = path_word(entries[0].path);
                state.trie.push(merge(&Nodes::new(), &mut entries, [0, 0]));
                for (expected_depth, expected) in [(2, [old, new]), (47, [0, 0])] {
                    let (path, depth, x, y) = proof::fork(&mut state, owner);
                    assert_eq!(path.words(), first);
                    assert_eq!(depth.words(), [expected_depth]);
                    assert_eq!([x.words()[0], y.words()[0]], expected);
                }
                for i in 0..3 {
                    if i > 0 {
                        for _ in 1..15 {
                            assert_eq!(proof::kept(&mut state).0.words(), [0]);
                        }
                    }
                    assert_eq!(proof::slot(&mut state).0.words(), word(i));
                }
                assert!(state.trie.is_empty());
            }
        }
    }

    #[test]
    fn deciding_a_dense_split_still_schedules_every_frozen_child() {
        let mut entries: [_; 16] = std::array::from_fn(|digit| {
            let mut path = [0; 64];
            path[0] = digit as u8;
            Entry {
                path,
                present: [true; 2],
                value: Value::Frozen(1, Link::Digest([digit as u8; 32])),
            }
        });
        let mut state = Coordinator::default();
        state.trie.push(merge(&Nodes::new(), &mut entries, [0, 0]));
        let (_, depth, old, new) = proof::fork(&mut state, U::from_words([0; 3]));
        assert_eq!(
            [depth.words()[0], old.words()[0], new.words()[0]],
            [0, 1, 1]
        );
        for digit in 0..16 {
            let (len, data) = proof::kept(&mut state);
            assert_eq!(len.words(), [32]);
            assert_eq!(data.words(), serialized(&[digit; 32]));
        }
        assert!(state.trie.is_empty());
    }

    #[test]
    #[should_panic(expected = "missing witness node")]
    fn query_below_extension_still_opens_the_child() {
        let rlp = [vec![0xe2, 0x12, 0xa0], vec![7; 32]].concat();
        let root = keccak256::hash(&rlp);
        let nodes = Nodes::from([(root, rlp)]);
        collect(
            &nodes,
            Link::root(root),
            [0; 64],
            0,
            &[[2; 64]],
            &mut |_| {},
        );
    }

    #[test]
    #[should_panic(expected = "missing witness node")]
    fn moved_sibling_without_known_kind_still_needs_its_body() {
        let entry = Entry {
            path: [0; 64],
            present: [true; 2],
            value: Value::Frozen(1, Link::Digest([7; 32])),
        };
        merge(&Nodes::new(), &mut [entry], [1, 0]);
    }
}
