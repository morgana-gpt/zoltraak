//! Two workers exchange N messages of M words in each direction.
pub mod communication;
pub mod reference;
pub use communication::State;
use communication::{allocate, packet, publish, publish_seed, spawn, spawn_result, subscribe};
use rcs::dsl::build::*;

const fn parameter(s: Option<&str>, default: usize) -> usize {
    let Some(s) = s else { return default };
    let b = s.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        assert!(b[i] >= b'0' && b[i] <= b'9');
        n = 10 * n + (b[i] - b'0') as usize;
        i += 1;
    }
    assert!(n > 0);
    n
}
pub const N: usize = parameter(option_env!("PING_PONG_N"), 2);
pub const M: usize = parameter(option_env!("PING_PONG_M"), 2);
pub const BITS: usize = M * 64;
pub const HANDLES: usize = N * 128;
pub type Metadata = ();
pub struct Configuration;
impl Config for Configuration {
    const WORD_BITS: usize = 64;
    type Metadata = Metadata;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

impl Configuration {
    pub const COMMUNICATION_PREFIX: u64 = 0x50494e47;
    pub const REQUEST_DOMAIN: u64 = 1 << 63;
    pub const REPLY_DOMAIN: u64 = (1 << 63) | 1;
}

fn step_word(word: u64, mask: u64) -> u64 {
    word.rotate_left(1) ^ mask
}

/// Each word is an affine transform of the preceding received word.
#[affine]
pub fn step(packet: U<BITS>, #[constant] mask: u64) -> U<BITS> {
    let mut words = packet.words();
    for word in words.as_mut() {
        *word = step_word(*word, mask);
    }
    U::from_words(words)
}

type B<'a> = Builder<'a, Configuration>;
fn pack_words<const BITS: usize>(input: &[u64]) -> U<BITS>
where
    rcs::dsl::build::uint::Width<BITS>: rcs::dsl::build::uint::Storage,
{
    use rcs::dsl::build::uint::{Storage, Width};
    let mut words = Width::<BITS>::zero();
    words.as_mut().copy_from_slice(input);
    U::from_words(words)
}
#[affine]
pub fn pack(input: [u64; 2 * N]) -> U<HANDLES> {
    pack_words(&input)
}
#[affine]
pub fn handle(packed: U<HANDLES>, #[constant] index: usize) -> u64 {
    packed.words().as_ref()[index]
}
fn handles(b: &mut B, packed: AffineUN) -> Vec<AffineUN> {
    (0..2 * N).map(|i| b.apply(handle, (packed, i))).collect()
}
fn call_tuple(b: &mut B, id: AffineUN, seed: AffineUN, handles: AffineUN) -> [AffineUN; 4] {
    [b.constant(64, &[3]), id, seed, handles]
}
#[component(unconstr_inputs=[BITS])]
pub fn root(b: &mut Builder<Configuration>) {
    let seed = b.to_wtns(b.unconstr_input(0));
    let mut ids = Vec::new();
    for _ in 0..2 * N {
        let [id] = allocate::apply(b, []);
        ids.push(b.to_wtns(id));
    }
    let ids: [AffineUN; 2 * N] = ids.try_into().unwrap();
    let packed = b.apply(pack, ids);
    let a = id!(worker_a);
    let [last] = spawn_result::apply(b, [a, seed, packed]);
    let last = b.to_wtns(last);
    let header = b.constant(64, &[4]);
    b.left(&[header, a, seed, packed, last]);
    let target = id!(worker_b);
    spawn::apply(b, [target, seed, packed]);
    let tuple = call_tuple(b, target, seed, packed);
    b.left(&tuple);
    b.unconstr_return([last]);
}
#[component(unconstr_inputs=[BITS,HANDLES])]
pub fn worker_a(b: &mut Builder<Configuration>) {
    let seed = b.to_wtns(b.unconstr_input(0));
    let packed = b.to_wtns(b.unconstr_input(1));
    let ids = handles(b, packed);
    let prefix = b.constant(64, &[Configuration::COMMUNICATION_PREFIX]);
    let request_domain = b.constant(64, &[Configuration::REQUEST_DOMAIN]);
    let reply_domain = b.constant(64, &[Configuration::REPLY_DOMAIN]);
    let mut previous = seed;
    let mut previous_key: Option<Val> = None;
    for i in 0..N {
        let mask = i as u64 + 1;
        let value = b.apply(step, (previous, mask));
        let mask = b.constant(64, &[mask]);
        if let Some(key) = previous_key {
            publish::apply(b, [ids[i].into(), key, mask.into()]);
        } else {
            publish_seed::apply(b, [ids[i], seed, mask]);
        }
        let [key] = subscribe::apply(b, [ids[N + i]]);
        previous_key = Some(key);
        let reply = packet::apply(b, key);
        previous = b.to_wtns(reply);
        b.left(&[prefix, request_domain, ids[i], value]);
        b.right(&[prefix, reply_domain, ids[N + i], previous]);
    }
    let header = b.constant(64, &[4]);
    b.right(&[header, id!(worker_a), seed, packed, previous]);
    b.unconstr_return([previous]);
}
#[component(unconstr_inputs=[BITS,HANDLES])]
pub fn worker_b(b: &mut Builder<Configuration>) {
    let seed = b.to_wtns(b.unconstr_input(0));
    let packed = b.to_wtns(b.unconstr_input(1));
    let tuple = call_tuple(b, id!(worker_b), seed, packed);
    b.right(&tuple);
    let ids = handles(b, packed);
    let prefix = b.constant(64, &[Configuration::COMMUNICATION_PREFIX]);
    let request_domain = b.constant(64, &[Configuration::REQUEST_DOMAIN]);
    let reply_domain = b.constant(64, &[Configuration::REPLY_DOMAIN]);
    for i in 0..N {
        let [key] = subscribe::apply(b, [ids[i]]);
        let request = packet::apply(b, key);
        let request = b.to_wtns(request);
        let mask = !(i as u64 + 1);
        let value = b.apply(step, (request, mask));
        let mask = b.constant(64, &[mask]);
        publish::apply(b, [ids[N + i].into(), key, mask.into()]);
        b.right(&[prefix, request_domain, ids[i], request]);
        b.left(&[prefix, reply_domain, ids[N + i], value]);
    }
}
component_registry!(COMPONENTS:[root,worker_a,worker_b]);
pub struct Target;
impl Program for Target {
    type Config = Configuration;
    type State = State;
    type Inputs = [u64; M];
    fn build() -> BuiltProgram {
        COMPONENTS.target(root::ID).build(&Configuration).unwrap()
    }
    fn inputs() -> Self::Inputs {
        std::array::from_fn(|i| 5 + (i as u64) * 7)
    }
    fn init_root(s: &mut State, _: usize, _: &'static Metadata) {
        s.begin();
    }
}
