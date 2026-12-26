//! Open one bounded input, use the ordinary ROM history for every read,
//! then close each published word once. The runner must bind each image
//! to its authenticated block field or trie leaf before accepting.
use super::*;
use crate::{
    boundary::publish_word,
    bytes::is_zero,
    keccak::{mask, take_word},
};

component_registry!(pub BUFFERS:[word,done,absorb,finish]);

const MAX_INPUT_BYTES: usize = 1 << 23;

impl Coordinator {
    /// Supply raw inputs in publication order. Returns the one-based ROM ID.
    pub fn supply_input(&mut self, bytes: Vec<u8>) -> u32 {
        self.buffers.push(bytes);
        (self.code_origin + self.buffers.len()).try_into().unwrap()
    }

    /// An isolated raw buffer for speculative decoding. Keep the original
    /// image number, without copying earlier inputs or their ROM histories.
    pub fn isolated_input(&self, image: u32) -> (Self, u32) {
        let bytes = self.input(image);
        let state = Self {
            code_origin: image as usize - 1,
            buffers: vec![bytes.to_vec()],
            ..Default::default()
        };
        (state, bytes.len().try_into().unwrap())
    }

    /// Isolate a speculative decoder only when this input can be opened.
    /// Reject out-of-range lengths before cloning any transaction bytes.
    pub fn try_isolated_input(&self, image: u32) -> Option<(Self, u32)> {
        let pos = (image.checked_sub(1)? as usize).checked_sub(self.code_origin)?;
        let n = self.buffers.get(pos)?.len();
        (1..=MAX_INPUT_BYTES)
            .contains(&n)
            .then(|| self.isolated_input(image))
    }

    fn input(&self, image: u32) -> &[u8] {
        &self.buffers[(image - 1) as usize - self.code_origin]
    }
}

#[doc(hidden)]
#[advice(ordered)]
pub fn input_len<S: EvmState>(s: &mut S, image: u32) -> u32 {
    s.evm().input(image).len().try_into().unwrap()
}

#[doc(hidden)]
#[advice(ordered)]
pub fn input_word<S: EvmState>(s: &mut S, image: u32, index: u32) -> U<256> {
    let input = s.evm().input(image);
    let start = index as usize * 32;
    let n = 32.min(input.len() - start);
    let mut word = [0; 32];
    word[..n].copy_from_slice(&input[start..start + n]);
    U::from_words(std::array::from_fn(|i| {
        u64::from_le_bytes(word[i * 8..][..8].try_into().unwrap())
    }))
}

#[must_use = "close every published input after its final read"]
pub struct Buffer {
    pub(super) image: Wire,
    pub(super) len: Wire,
}

impl Buffer {
    /// Use a consecutive image number, beginning at one. Only nonempty
    /// inputs are published. EIP-7934 limits the entire encoded block.
    pub fn open<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        image: Wire,
    ) -> Self {
        let b = call.clock().b;
        let [len] = input_len::apply(b, [width(image, 32)]);
        let len = b.to_wtns(len);
        let max = b.constant(32, &[MAX_INPUT_BYTES as u64]);
        let none = zero(b, 32);
        before(b, none, len);
        at_most(b, len, max);
        let opening = zero(b, 1);
        call.call_tail_only(id!(word), &[image, none, len, opening], []);
        Self { image, len }
    }
    pub fn bytes(&self, b: &mut Builder<impl Config>) -> Range {
        Range {
            image: self.image,
            start: zero(b, 32),
            end: self.len,
        }
    }
    pub fn close<'cfg, C: CallConvention + 'cfg>(self, call: &mut impl Clock<'cfg, C>) {
        let b = call.clock().b;
        let first = zero(b, 32);
        let close = b.constant(1, &[1]);
        call.call_tail_only(id!(word), &[self.image, first, self.len, close], []);
    }
}

const WORD: [usize; 5] = [32, 32, 32, 1, 64];
#[component(wtns_inputs=WORD)]
pub fn word(b: &mut Builder) {
    let [image, index, left, close] = std::array::from_fn(|i| b.wtns_input(i));
    let (n, rest) = take_word(b, left);
    if b.branch(close) {
        b.close_code(image, index);
    } else {
        let [raw] = input_word::apply(b, [image, index]);
        let word = b.to_wtns(raw);
        let chunk = Chunk::checked(b, word, n);
        publish_word(b, image, index, chunk.word);
    }
    let last = is_zero(b, rest);
    let again = b.apply(not, last);
    let next = [image, bump(b, index), rest, close];
    TailOnly::receive(b).finish_loop(again, &next, (id!(done), &next), []);
}

#[component(wtns_inputs=WORD)]
pub fn done(b: &mut Builder) {
    TailOnly::receive(b).reply([]);
}

impl Range {
    /// Append this subrange to an incremental digest. This also handles
    /// unaligned starts, such as a typed transaction's unsigned payload.
    pub fn absorb<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
        hash: Keccak256,
    ) -> Keccak256 {
        let b = call.clock().b;
        let empty = self.empty(b);
        if b.branch(empty) {
            return hash;
        }
        let [state, used] = call.call_clocked(
            id!(absorb),
            &[self.image, self.start, self.end, hash.state, hash.used],
            [1600, 8],
        );
        Keccak256 { state, used }
    }

    pub fn digest<'cfg, C: CallConvention + 'cfg>(self, call: &mut impl Clock<'cfg, C>) -> Wire {
        let hash = Keccak256::new(call.clock().b);
        self.absorb(call, hash).finish_stack(call.clock().b)
    }
}

const ABSORB: [usize; 7] = [32, 32, 32, 1600, 8, 64, 40];
#[component(wtns_inputs=ABSORB)]
pub fn absorb(b: &mut Builder) {
    let [image, start, end, state, used] = std::array::from_fn(|i| b.wtns_input(i));
    let mut hash = Keccak256 { state, used };
    let mut call = Clocked::receive(b);
    let [raw] = call.call_clocked(id!(rlp::window), &[image, start, end], [264]);
    let b = &mut *call.b;
    let left = checked_sub(b, end, start);
    let (n, rest) = take_word(b, left);
    let raw = b.apply(split, (raw, 256)).0;
    let keep = mask(b, n);
    let word = b.and(raw, keep);
    hash.update(b, Chunk { word, len: n });
    let pos = checked_sub(b, end, rest);
    let last = is_zero(b, rest);
    let again = b.apply(not, last);
    let next = [image, pos, end, hash.state, hash.used];
    call.finish_loop(again, &next, (id!(finish), &next), [1600, 8]);
}

#[component(wtns_inputs=ABSORB)]
pub fn finish(b: &mut Builder) {
    let result = [b.wtns_input(3), b.wtns_input(4)];
    Clocked::receive(b).reply(result);
}

#[test]
fn speculative_decoding_checks_the_image_and_size_before_copying() {
    let mut state = Coordinator::default();
    let empty = state.supply_input(Vec::new());
    let valid = state.supply_input(vec![17, 29]);
    let limit = state.supply_input(vec![0; MAX_INPUT_BYTES]);
    let large = state.supply_input(vec![0; MAX_INPUT_BYTES + 1]);
    assert_eq!(
        state.try_isolated_input(limit).unwrap().1 as usize,
        MAX_INPUT_BYTES
    );
    for image in [0, empty, large, large + 1] {
        assert!(state.try_isolated_input(image).is_none());
    }
    let (single, n) = state.try_isolated_input(valid).unwrap();
    assert_eq!(n, 2);
    assert_eq!(single.input(valid), &[17, 29]);
    assert!(single.try_isolated_input(empty).is_none());
    assert_eq!(single.try_isolated_input(valid).unwrap().1, 2);
}
