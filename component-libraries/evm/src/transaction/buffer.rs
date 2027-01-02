//! Open one bounded input, use the ordinary ROM history for every read,
//! then close each published word once. The runner must bind each image
//! to its authenticated block field or trie leaf before accepting.
use super::*;
use crate::{boundary::publish_word, bytes::stream::take_word};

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
    pub(super) image: Bits<32>,
    pub(super) len: Bits<32>,
}

impl Buffer {
    /// Use a consecutive image number, beginning at one. Only nonempty
    /// inputs are published. EIP-7934 limits the entire encoded block.
    pub fn open<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        image: Wire,
    ) -> Self {
        let b = call.clock().b;
        let [len] = input_len::apply(b, [image.expect_width(32)]);
        let len = b.to_wtns(len);
        let len = b.typed(len);
        let max = b.literal(MAX_INPUT_BYTES as u64);
        let first = b.literal(0);
        first.assert_lt(b, len);
        len.assert_le(b, max);
        let input = Self {
            image: b.typed(image),
            len,
        };
        let words = Words {
            image: input.image,
            index: first,
            left: len,
            close: b.literal(0),
        };
        call.call_tail_record::<()>(id!(word), words);
        input
    }

    pub fn bytes(&self, b: &mut Builder<impl Config>) -> Range {
        Range {
            image: self.image,
            start: b.literal(0),
            end: self.len,
        }
    }
    pub fn close<'cfg, C: CallConvention + 'cfg>(self, call: &mut impl Clock<'cfg, C>) {
        let b = call.clock().b;
        let words = Words {
            image: self.image,
            index: b.literal(0),
            left: self.len,
            close: b.literal(1),
        };
        call.call_tail_record::<()>(id!(word), words);
    }
}

#[derive(Lanes)]
struct Words {
    image: Bits<32>,
    index: Bits<32>,
    left: Bits<32>,
    close: Bits<1>,
}

#[component(wtns_inputs=crate::tail_only::<Words>())]
pub fn word(b: &mut Builder) {
    let mut input: Words = b.input_lanes(0);
    let (n, rest) = take_word(b, input.left);
    let image = input.image.untyped();
    let index = input.index.untyped();
    if input.close.branch(b) {
        b.close_code(image, index);
    } else {
        let [raw] = input_word::apply(b, [image, index]);
        let word = b.to_wtns(raw);
        let chunk = Chunk::checked(b, word, n.untyped());
        publish_word(b, image, index, chunk.word());
    }
    let again = rest.is_zero(b).not(b);
    input.index = input.index.checked_increment(b);
    input.left = rest;
    TailOnly::receive(b).finish_record::<()>(again, input, id!(done));
}

#[component(wtns_inputs=crate::tail_only::<Words>())]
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
        if self.is_empty(b).branch(b) {
            return hash;
        }
        call.call_record(id!(absorb), Absorb { input: self, hash })
    }

    /// Consume the next word of a nonempty range, then advance the
    /// cursor. The flag tells the caller whether to request another word.
    pub(super) fn consume_word<C: CallConvention>(
        &mut self,
        call: &mut Clocked<C>,
        consume: impl FnOnce(&mut Builder<C>, Bits<264>, Bits<6>),
    ) -> Bits<1> {
        let raw = self.window(call);
        let left = self.len(call.b);
        let (n, rest) = take_word(call.b, left);
        consume(call.b, raw, n);
        self.start = self.end.checked_sub(call.b, rest);
        rest.is_zero(call.b).not(call.b)
    }

    pub fn digest<'cfg, C: CallConvention + 'cfg>(
        self,
        call: &mut impl Clock<'cfg, C>,
    ) -> Bits<256> {
        let hash = Keccak256::new(call.clock().b);
        let digest = self.absorb(call, hash).finish_stack(call.clock().b);
        call.clock().b.typed(digest)
    }
}

#[derive(Lanes)]
struct Absorb {
    input: Range,
    hash: Keccak256,
}

#[component(wtns_inputs=clocked::<Absorb>())]
pub fn absorb(b: &mut Builder) {
    let (mut call, mut stream) = Clocked::receive_record::<Absorb>(b);
    let again = stream.input.consume_word(&mut call, |b, raw, n| {
        let chunk = Chunk::from_window(b, raw, n);
        stream.hash.update(b, chunk);
    });
    call.finish_record::<Keccak256>(again, stream, id!(finish));
}

#[component(wtns_inputs=clocked::<Absorb>())]
pub fn finish(b: &mut Builder) {
    let (call, input) = Clocked::receive_record::<Absorb>(b);
    call.reply_record(input.hash);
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
