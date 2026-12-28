//! One height-32 leanXMSS tree. Each execution verifies a single public claim.
//! Independent claims share the same key and are batched by the application.
use rcs::dsl::build::{
    custom::keccak,
    helpers::{checked_add, conditional_swap},
    primitives::{join, not, split, zero_ext_high},
    *,
};

pub mod signature;
use signature::{chain_value, index_and_randomizer, sibling};

pub struct Xmss;
impl Config for Xmss {
    const WORD_BITS: usize = 64;
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

// Every target has a single fixed signature. Use the backend's Keccak ABI for
// all of them so a message for one component cannot satisfy another's receipt.
impl CallConvention for Xmss {
    fn call_tuple(
        b: &mut Builder<Self>,
        target: AffineUN,
        args: &[AffineUN],
        results: &[AffineUN],
    ) -> Vec<AffineUN> {
        let call = b.constant(64, &[0]);
        [&[call, target][..], args, results].concat()
    }
}

type B<'a> = Builder<'a, Xmss>;
type Wire = AffineUN;

// The two-bit WOTS digit is the actual target ID. A chain can start at exactly
// one of these four positions. No independent advice selects the branch.
component_registry!(pub COMPONENTS: [
    chain_0 = 0, chain_1 = 1, chain_2 = 2, chain_3 = 3,
    verify, chains, path, short_hash, keccak, check_root,
]);

pub struct Target;
impl Program for Target {
    type Config = Xmss;
    type State = signature::Signature;
    type Inputs = [u64; 8];
    fn build() -> BuiltProgram {
        COMPONENTS.target(verify::ID).build(&Xmss).unwrap()
    }
    // Initial capacities per signature. The four digit counts vary with the
    // message, so use their average and let the streams grow when needed.
    fn allocation_hints() -> &'static [(usize, usize)] {
        &[
            (literal_id!(COMPONENTS; chain_0), 16),
            (literal_id!(COMPONENTS; chain_1), 16),
            (literal_id!(COMPONENTS; chain_2), 16),
            (literal_id!(COMPONENTS; chain_3), 16),
            (literal_id!(COMPONENTS; verify), 1),
            (literal_id!(COMPONENTS; chains), 8),
            (literal_id!(COMPONENTS; path), 32 / PATH_CHUNK - 1),
            (literal_id!(COMPONENTS; check_root), 1),
            (literal_id!(COMPONENTS; short_hash), 60),
            (literal_id!(COMPONENTS; keccak), 100),
        ]
    }

    fn inputs() -> Self::Inputs {
        [0; 8]
    }
}

pub fn public_tuple(claim: [u64; 8]) -> Vec<u64> {
    let entry = literal_id!(COMPONENTS; verify);
    [0, entry as u64].into_iter().chain(claim).collect()
}

#[component(wtns_inputs = [128, 128, 256])]
pub fn verify(b: &mut Builder<Xmss>) {
    let [root, pp, message] = std::array::from_fn(|i| b.wtns_input(i));
    let [index, randomizer] = index_and_randomizer::apply(b, []);
    let index = b.to_wtns(index);
    let randomizer = b.to_wtns(randomizer);
    let addr = b.apply(address, (index, 12, 0));
    let payload = b.apply(message_payload, (message, randomizer));
    let [digest] = b.call_sync(id!(short_hash), &[pp, addr, payload], [128]);

    let mut checksum = b.constant(8, &[0]);
    let mut endpoints = Vec::with_capacity(128);
    // Keep all eight groups local: a split after four would carry both
    // the Keccak state and the remaining WOTS digits across a call.
    for (i, group) in b.apply(digit_blocks, digest).into_iter().enumerate() {
        let (values, total) = chain_group(b, pp, index, i, group, checksum);
        checksum = total;
        endpoints.extend(b.apply(words, values));
    }
    let expected = b.constant(8, &[133]);
    b.assert_and(checksum, checksum, expected);

    let node = leaf(b, pp, index, &endpoints);
    let height = b.constant(6, &[0]);
    b.call_sync(id!(path), &[root, node, pp, index, height], []);
    b.wtns_return([]);
}

#[scoped]
fn chain_group(
    b: &mut Builder<Xmss>,
    pp: Wire,
    index: Wire,
    block: usize,
    digits: Wire,
    checksum: Wire,
) -> (Wire, Wire) {
    let block = b.constant(3, &[block as u64]);
    let [values, sum] = b.call_sync(id!(chains), &[pp, index, block, digits], [1024, 8]);
    (values, checked_add(b, checksum, sum))
}

#[component(wtns_inputs = [128, 32, 3, 16])]
pub fn chains(b: &mut Builder<Xmss>) {
    let [pp, index, block, digits] = std::array::from_fn(|i| b.wtns_input(i));
    let mut checksum = b.constant(8, &[0]);
    let mut endpoints = [pp; 8];
    for (i, digit) in b.apply(base_four, digits).into_iter().enumerate() {
        let slot = b.constant(3, &[i as u64]);
        let ordinal = b.apply(join, (slot, block));
        let [value] = chain_value::apply(b, [ordinal]);
        let value = b.to_wtns(value);
        let target = b.apply(zero_ext_high, (digit, 64));
        [endpoints[i]] = b.call_sync(target, &[pp, index, ordinal, value], [128]);
        let addend = b.apply(zero_ext_high, (digit, 8));
        checksum = checked_add(b, checksum, addend);
    }
    let values = b.apply(pack_chains, endpoints);
    b.wtns_return([values, checksum]);
}

#[component(wtns_inputs = [128, 32, 6, 128])]
pub fn chain_0(b: &mut Builder<Xmss>) {
    chain(b, 0);
}
#[component(wtns_inputs = [128, 32, 6, 128])]
pub fn chain_1(b: &mut Builder<Xmss>) {
    chain(b, 1);
}
#[component(wtns_inputs = [128, 32, 6, 128])]
pub fn chain_2(b: &mut Builder<Xmss>) {
    chain(b, 2);
}
#[component(wtns_inputs = [128, 32, 6, 128])]
pub fn chain_3(b: &mut Builder<Xmss>) {
    chain(b, 3);
}

fn chain(b: &mut B, start: usize) {
    let [pp, index, ordinal, mut node] = std::array::from_fn(|i| b.wtns_input(i));
    for step in start..3 {
        let addr = b.apply(address, (index, 1, step));
        let payload = b.apply(chain_payload, (node, ordinal));
        [node] = b.call_sync(id!(short_hash), &[pp, addr, payload], [128]);
    }
    b.wtns_return([node]);
}

// Each Merkle level needs 1,861 new witness bits: a sibling, a swap,
// a Keccak output and five carry bits. Two levels cover the 422-bit
// context just over eight times. Each step has its own V-SPARK scope.
const PATH_CONTEXT: [usize; 5] = [128, 128, 128, 32, 6];
pub const PATH_CHUNK: usize = 2;
const _: () = assert!(PATH_CHUNK > 0 && PATH_CHUNK < 32 && 32 % PATH_CHUNK == 0);

#[component(wtns_inputs = PATH_CONTEXT)]
pub fn path(b: &mut Builder<Xmss>) {
    let next = path_chunk(b);
    // Both branches take the exact same context. Only the component ID
    // changes when the next chunk will reach the top of the tree.
    let [_, _, _, _, height] = next;
    let step = b.constant(6, &[PATH_CHUNK as u64]);
    let end = checked_add(b, height, step);
    let (_, last) = b.apply(split, (end, 5));
    let again = b.apply(not, last);
    b.finish_loop(again, &next, (id!(check_root), &next));
}

fn path_chunk(b: &mut B) -> [Wire; 5] {
    let [root, mut node, pp, mut position, mut height] = std::array::from_fn(|i| b.wtns_input(i));
    for _ in 0..PATH_CHUNK {
        (node, position, height) = ascend(b, node, pp, position, height);
    }
    [root, node, pp, position, height]
}

#[scoped]
fn ascend(
    b: &mut Builder<Xmss>,
    node: Wire,
    pp: Wire,
    position: Wire,
    height: Wire,
) -> (Wire, Wire, Wire) {
    let one = b.constant(6, &[1]);
    let height = checked_add(b, height, one);
    let [other] = sibling::apply(b, [height]);
    let other = b.to_wtns(other);
    let (right_child, parent_index) = b.apply(split, (position, 1));
    let (left, right) = conditional_swap(b, right_child, node, other);
    let addr = b.apply(parent_address, (parent_index, height));
    let payload = b.apply(node_payload, (left, right));
    let parent = hash(b, pp, addr, payload);
    let position = b.apply(zero_ext_high, (parent_index, 32));
    (parent, position, height)
}

#[component(wtns_inputs = PATH_CONTEXT)]
pub fn check_root(b: &mut Builder<Xmss>) {
    let [root, node, _, _, height] = path_chunk(b);
    let top = b.constant(6, &[32]);
    b.assert_and(height, height, top);
    b.assert_and(node, node, root);
    b.wtns_return([]);
}

#[component(wtns_inputs = [128, 64, 448])]
pub fn short_hash(b: &mut Builder<Xmss>) {
    let [pp, addr, payload] = std::array::from_fn(|i| b.wtns_input(i));
    let digest = hash(b, pp, addr, payload);
    b.wtns_return([digest]);
}

fn hash(b: &mut B, pp: Wire, addr: Wire, payload: Wire) -> Wire {
    let input = b.apply(short_state, (pp, addr, payload));
    let output = b.keccak_f(id!(keccak), input);
    b.apply(split, (output, 128)).0
}

fn leaf(b: &mut B, pp: Wire, index: Wire, endpoints: &[Wire]) -> Wire {
    let (p0, p1) = b.apply(split, (pp, 64));
    let addr = b.apply(address, (index, 2, 0));
    let zero = b.constant(64, &[0]);
    let one = b.constant(64, &[1]);
    let end = b.constant(64, &[1 << 63]);
    let blocks = [
        &[p0, p1, addr, zero][..],
        endpoints,
        &[one, zero, zero, end],
    ]
    .concat();
    let mut state = b.constant(1600, &[0; 25]);
    let (rates, tail) = blocks.as_chunks::<17>();
    assert!(
        tail.is_empty() && rates.len() == 8,
        "expected eight full Keccak blocks"
    );
    for rate in rates {
        state = absorb_block(b, state, *rate);
    }
    b.apply(split, (state, 128)).0
}

#[scoped]
fn absorb_block(b: &mut Builder<Xmss>, state: Wire, rate: [Wire; 17]) -> Wire {
    let input = b.apply(absorb, (state, rate));
    b.keccak_f(id!(keccak), input)
}

pub mod encoding;
use encoding::*;
