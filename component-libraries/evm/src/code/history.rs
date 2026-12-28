//! Slot zero seals an image. Slots 1..=ceil(len/32) hold code words.
//! Every chain starts at publication, advances strictly on reads and ends
//! in the block's unique descending enumeration of the sealed images.
use crate::{Context, Coordinator, EvmState, Wire, Word, bytes::is_zero, channels::*};
use rcs::dsl::build::{
    Builder, CallConvention, Config, U, advice, component, helpers::*, id, primitives::*,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

mod decoded;

#[derive(Clone, Copy)]
struct Record {
    time: u64,
    data: Word,
    extra: u32,
}

#[derive(Default)]
struct Image {
    header: Option<Record>,
    words: Vec<Record>,
    source: Arc<[u8]>,
    decoded: Option<Arc<decoded::Index>>,
}

#[derive(Default)]
pub(crate) struct Images {
    entries: Vec<Image>,
    sealed: HashMap<Word, u32>,
    advice: HashMap<Word, Arc<[u8]>>,
    // Replay stores only touched slots for IDs at or below this boundary.
    // The ordinary entries vector holds every image allocated after it.
    base: u32,
    prior: Vec<((u32, u32), Record)>,
    recent: [usize; 2],
    prior_code: HashMap<u32, Arc<decoded::Index>>,
    recent_code: Option<(u32, Arc<decoded::Index>)>,
    instruction_times: decoded::Times,
    recording: Option<Box<Recording>>,
}

#[derive(Default)]
struct Recording {
    start: Images,
    hashes: HashSet<Word>,
    last_code: u32,
}

impl Coordinator {
    /// Supply each account code preimage once, in any order. The key is
    /// only a hint for WG1. Every load authenticates the actual bytes.
    pub fn supply_code(&mut self, hash: Word, bytes: Vec<u8>) {
        self.images.remember(hash);
        self.images.advice.insert(hash, bytes.into());
    }
}

impl Images {
    pub(crate) fn begin_recording(&mut self) {
        assert!(self.recording.is_none() && self.base == 0);
        let mut recording = Box::<Recording>::default();
        recording.start.base = self.last_id();
        self.recording = Some(recording);
    }

    pub(crate) fn finish_recording(&mut self) -> Self {
        let mut start = self.recording.take().expect("no image recording").start;
        start.prior.sort_unstable_by_key(|&(key, _)| key);
        start
    }

    // Resolution, publication and delegation can all touch the same hash.
    // Remember both mappings before the first access, including a miss.
    fn remember(&mut self, hash: Word) {
        if let Some(recording) = &mut self.recording
            && recording.hashes.insert(hash)
        {
            if let Some(&id) = self.sealed.get(&hash) {
                recording.start.sealed.insert(hash, id);
            }
            if let Some(bytes) = self.advice.get(&hash) {
                recording.start.advice.insert(hash, Arc::clone(bytes));
            }
        }
    }

    fn last_id(&self) -> u32 {
        self.base
            .checked_add(self.entries.len().try_into().unwrap())
            .unwrap()
    }

    fn index(&self, id: u32) -> usize {
        assert!(id > self.base, "image predates this execution");
        (id - self.base - 1) as usize
    }

    fn image(&mut self, id: u32) -> &mut Image {
        let index = self.index(id);
        &mut self.entries[index]
    }

    fn record(&mut self, id: u32, slot: u32) -> &mut Record {
        if id <= self.base {
            // Code fetches alternate between a header and a nearby word.
            let key = (id, slot);
            let cached = &mut self.recent[usize::from(slot != 0)];
            if self.prior.get(*cached).is_none_or(|entry| entry.0 != key) {
                *cached = self
                    .prior
                    .binary_search_by_key(&key, |entry| entry.0)
                    .expect("missing image slot in transaction replay");
            }
            return &mut self.prior[*cached].1;
        }
        let image = self.image(id);
        let header = image.header.as_mut().expect("unsealed code image");
        if slot == 0 {
            header
        } else {
            &mut image.words[slot as usize - 1]
        }
    }
}

#[advice(ordered)]
pub fn allocate<S: EvmState>(s: &mut S) -> u32 {
    let images = &mut s.evm().images;
    images.entries.push(Image::default());
    images.last_id()
}

// A hint only. The resolver authenticates a hit against slot zero.
#[advice(ordered)]
pub fn find<S: EvmState>(s: &mut S, hash: U<256>) -> u32 {
    let images = &mut s.evm().images;
    let hash = hash.words();
    images.remember(hash);
    images.sealed.get(&hash).copied().unwrap_or(0)
}

#[advice(ordered)]
pub fn source_len<S: EvmState>(s: &mut S, id: u32, hash: U<256>) -> u32 {
    let images = &mut s.evm().images;
    let hash = hash.words();
    images.remember(hash);
    let data = images
        .advice
        .get(&hash)
        .expect("missing code preimage")
        .clone();
    let len = data.len().try_into().unwrap();
    images.image(id).source = data;
    len
}

#[advice(ordered)]
pub fn source_word<S: EvmState>(s: &mut S, id: u32, index: u32) -> U<256> {
    let data = &s.evm().images.image(id).source;
    let offset = index as usize * 32;
    let mut buf = [0; 32];
    let n = 32.min(data.len() - offset);
    buf[..n].copy_from_slice(&data[offset..offset + n]);
    U::from_words(std::array::from_fn(|i| {
        u64::from_le_bytes(buf[i * 8..i * 8 + 8].try_into().unwrap())
    }))
}

#[advice(ordered)]
pub fn publish<S: EvmState>(s: &mut S, id: u32, slot: u32, time: u64, data: U<256>, extra: u32) {
    let images = &mut s.evm().images;
    let record = Record {
        time,
        data: data.words(),
        extra,
    };
    if slot == 0 {
        images.remember(record.data);
    }
    let index = images.index(id);
    let image = &mut images.entries[index];
    assert!(image.header.is_none(), "code image already sealed");
    if slot == 0 {
        image.decoded = Some(Arc::new(decoded::Index::new(&image.words, extra)));
        image.header = Some(record);
        image.source = Arc::default();
        // Code deposited by CREATE or EIP-7702 may be loaded later in the
        // same block. The code hash in the account is journaled separately.
        images.sealed.insert(record.data, id);
        images.advice.entry(record.data).or_insert_with(|| {
            let words = &image.words;
            let mut bytes = Vec::with_capacity(32 * words.len());
            for word in words {
                for lane in word.data {
                    bytes.extend(lane.to_le_bytes());
                }
            }
            bytes.truncate(extra as usize);
            bytes.into()
        });
    } else {
        assert_eq!(slot as usize, image.words.len() + 1);
        image.words.push(record);
    }
}

#[advice(ordered)]
pub fn lookup<S: EvmState>(s: &mut S, id: u32, slot: u32, time: u64) -> (u64, U<256>, u32) {
    let images = &mut s.evm().images;
    let record = images.record(id, slot);
    assert!(record.time < time, "non-increasing image timestamp");
    let prior = *record;
    record.time = time;
    // The low 40 bits count steps. Only a slot's first read in this
    // transaction crosses a transaction boundary. Fresh publications
    // already carry its prefix and will be reproduced by the replay.
    if prior.time >> 40 != time >> 40
        && let Some(recording) = &mut images.recording
        && id <= recording.start.base
    {
        recording.start.prior.push(((id, slot), prior));
    }
    (prior.time, U::from_words(prior.data), prior.extra)
}

#[advice(ordered)]
pub fn last_image<S: EvmState>(s: &mut S) -> u32 {
    s.evm().images.last_id()
}

#[advice(ordered)]
pub fn last_access<S: EvmState>(s: &mut S, id: u32, slot: u32) -> (u64, U<256>, u32) {
    let record = s.evm().images.record(id, slot);
    (record.time, U::from_words(record.data), record.extra)
}

pub(super) fn put(
    b: &mut Builder<impl Config>,
    id: Wire,
    slot: Wire,
    time: Wire,
    data: Wire,
    extra: Wire,
) {
    let args = [id, slot, time, data, extra];
    publish::apply(b, args);
    Channel::Executable.send(b, &args);
}

pub(super) fn get(ctx: &mut Context<impl Config>, id: Wire, slot: Wire) -> (Wire, Wire) {
    let time = ctx.tick().full(ctx.b);
    get_at(ctx.b, id, slot, time)
}

pub(super) fn get_at(
    b: &mut Builder<impl Config>,
    id: Wire,
    slot: Wire,
    time: Wire,
) -> (Wire, Wire) {
    let [prev, data, extra] =
        lookup::apply(b, [width(id, 32), width(slot, 32), time]).map(|v| b.to_wtns(v));
    before(b, prev, time);
    Channel::Executable.receive(b, &[id, slot, prev, data, extra]);
    Channel::Executable.send(b, &[id, slot, time, data, extra]);
    (data, extra)
}

pub(super) fn word_count(b: &mut Builder<impl Config>, len: Wire) -> Wire {
    let wide = b.apply(zero_ext_high, (width(len, 32), 33));
    let bias = b.constant(33, &[31]);
    let rounded = checked_add(b, wide, bias);
    let (_, words) = b.apply(split, (rounded, 5));
    b.apply(zero_ext_high, (words, 32))
}

/// Invoke exactly once at the block boundary, after the last code read.
/// The endpoint is advice. Each published header and word must balance
/// one unique close, including for an empty or reverted image.
pub fn close_images(b: &mut Builder<impl CallConvention>) {
    let [n] = last_image::apply(b, []);
    let id = b.to_wtns(n);
    let first = zero(b, 32);
    let empty = is_zero(b, id);
    let target = select(b, empty, id!(closed), id!(close_step));
    b.call_sync(target, &[id, first], []);
}

#[component(wtns_inputs = [32,32])]
pub fn close_step(b: &mut Builder) {
    let id = b.wtns_input(0);
    let slot = b.wtns_input(1);
    let [time, data, extra] = last_access::apply(b, [id, slot]).map(|v| b.to_wtns(v));
    Channel::Executable.receive(b, &[id, slot, time, data, extra]);
    let one = b.constant(32, &[1]);
    let prev_id = checked_sub(b, id, one);
    let header = is_zero(b, slot);
    let count = word_count(b, extra);
    let prev_slot = wrapping_sub(b, slot, one);
    let next = select(b, header, count, prev_slot);
    let end = is_zero(b, next);
    let id = select(b, end, prev_id, id);
    let empty = is_zero(b, id);
    let again = b.apply(not, empty);
    b.finish_loop(again, &[id, next], (id!(closed), &[id, next]));
}

#[component(wtns_inputs = [32,32])]
pub fn closed(b: &mut Builder) {
    let clear = zero(b, 32);
    equal(b, b.wtns_input(0), clear);
    equal(b, b.wtns_input(1), clear);
    b.wtns_return([]);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TX: u64 = 1 << 40;

    fn word(n: u64) -> U<256> {
        U::from_words([n, 0, 0, 0])
    }

    #[test]
    fn replay_keeps_slot_times_and_absolute_image_numbers() {
        let mut block = Coordinator::default();
        let hash = word(91);
        let id = allocate(&mut block);
        publish(&mut block, id, 1, TX + 1, word(7), 0);
        publish(&mut block, id, 2, TX + 2, word(0x5b), 1);
        publish(&mut block, id, 0, TX + 3, hash, 33);
        let unused = allocate(&mut block);
        publish(&mut block, unused, 0, TX + 4, word(92), 0);

        let run = |s: &mut Coordinator| {
            let t = 2 * TX;
            assert_eq!(last_image(s), 2);
            assert_eq!(find(s, hash), id);
            assert_eq!(lookup(s, id, 2, t + 1), (TX + 2, word(0x5b), 1));
            assert_eq!(lookup(s, id, 0, t + 2), (TX + 3, hash, 33));
            assert_eq!(lookup(s, id, 2, t + 3), (t + 1, word(0x5b), 1));
            // Publishing the same digest updates the hint but leaves the
            // first image's read history intact.
            let next = allocate(s);
            assert_eq!(next, 3);
            publish(s, next, 1, t + 4, word(7), 0);
            publish(s, next, 2, t + 5, word(0x5b), 1);
            publish(s, next, 0, t + 6, hash, 33);
            assert_eq!(find(s, hash), next);
            assert_eq!(lookup(s, next, 0, t + 7), (t + 6, hash, 33));
            assert_eq!(lookup(s, id, 0, t + 8), (t + 2, hash, 33));
            assert_eq!(last_access(s, id, 2), (t + 3, word(0x5b), 1));
        };

        block.images.begin_recording();
        run(&mut block);
        let images = block.images.finish_recording();
        assert!(images.entries.is_empty());
        assert_eq!(images.prior.len(), 2);
        assert_eq!(images.sealed.len(), 1);
        assert_eq!(images.advice.len(), 1);
        // The serial execution can advance independently of the replay.
        assert_eq!(lookup(&mut block, id, 0, 3 * TX), (2 * TX + 8, hash, 33));
        run(&mut Coordinator {
            images,
            ..Default::default()
        });
        assert_eq!(last_access(&mut block, id, 0), (3 * TX, hash, 33));
    }

    #[test]
    fn replay_shares_prior_preimages_and_regenerates_delegations() {
        let mut block = Coordinator::default();
        let (existing, delegation) = (word(9), word(10));
        block.supply_code(existing.words(), (0..33).collect());
        block.supply_code(word(11).words(), vec![7]);
        let run = |s: &mut Coordinator| {
            assert_eq!(find(s, existing), 0);
            let id = allocate(s);
            assert_eq!(id, 1);
            assert_eq!(source_len(s, id, existing), 33);
            let first = source_word(s, id, 0);
            let last = source_word(s, id, 1);
            assert_eq!(last, word(32));
            publish(s, id, 1, TX + 1, first, 0);
            publish(s, id, 2, TX + 2, last, 0);
            publish(s, id, 0, TX + 3, existing, 33);
            assert_eq!(find(s, existing), id);

            let code = U::<184>::from_words([0x0001ef, 12, 34]);
            crate::transaction::authorization::remember(s, delegation, code);
            let next = allocate(s);
            assert_eq!(source_len(s, next, delegation), 23);
            let bytes = source_word(s, next, 0);
            assert_eq!(bytes.words(), [0x0001ef, 12, 34, 0]);
            publish(s, next, 1, TX + 4, bytes, 0);
            publish(s, next, 0, TX + 5, delegation, 23);
            assert_eq!(find(s, delegation), 2);
        };
        block.images.begin_recording();
        run(&mut block);
        let images = block.images.finish_recording();
        assert!(images.prior.is_empty() && images.sealed.is_empty());
        assert_eq!(images.advice.len(), 1);
        assert!(Arc::ptr_eq(
            &images.advice[&existing.words()],
            &block.images.advice[&existing.words()],
        ));
        run(&mut Coordinator {
            images,
            ..Default::default()
        });
    }
}
