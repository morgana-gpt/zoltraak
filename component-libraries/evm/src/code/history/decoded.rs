//! Decode the sealed words themselves, independently of the preimage hints.
//! Replay shares this immutable index and owns its instruction read times.
use super::{Images, Record, Word};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
enum Entry {
    Payload,
    Ordinary(u8),
    Push { opcode: u8, index: u16 },
}

impl Entry {
    fn opcode(self) -> u8 {
        match self {
            Self::Ordinary(opcode) | Self::Push { opcode, .. } => opcode,
            Self::Payload => panic!("instruction fetch inside PUSH data"),
        }
    }
}

// At most 32,768 PUSH instructions start in any 64 KiB of bytecode.
// Use a small relative offset even though the full image has a u32 length.
const REGION: usize = 1 << 16;

pub(super) struct Index {
    // Byte PC is the index. Only PUSH1..PUSH32 need a full stack word.
    entries: Vec<Entry>,
    immediates: Vec<Word>,
    bases: Vec<u32>,
}

impl Index {
    pub(super) fn new(words: &[Record], len: u32) -> Self {
        let byte = |pc: usize| {
            let lane = words[pc / 32].data[pc % 32 / 8];
            (lane >> (8 * (pc % 8))) as u8
        };
        let len = len as usize;
        let mut entries = vec![Entry::Payload; len];
        let mut immediates = Vec::new();
        let mut bases = Vec::with_capacity(len.div_ceil(REGION));
        let mut pc = 0;
        while pc < len {
            if pc / REGION == bases.len() {
                bases.push(immediates.len().try_into().unwrap());
            }
            let opcode = byte(pc);
            if (0x60..=0x7f).contains(&opcode) {
                let width = usize::from(opcode - 0x5f);
                let available = width.min(len - pc - 1);
                let mut value = [0; 4];
                // Stack limbs are low first. Place each byte relative to the
                // declared width so a truncated immediate has zero low bytes.
                for i in 0..available {
                    let pos = width - 1 - i;
                    value[pos / 8] |= u64::from(byte(pc + 1 + i)) << (8 * (pos % 8));
                }
                entries[pc] = Entry::Push {
                    opcode,
                    index: (immediates.len() - bases[pc / REGION] as usize)
                        .try_into()
                        .unwrap(),
                };
                immediates.push(value);
                pc += 1 + available;
            } else {
                entries[pc] = Entry::Ordinary(opcode);
                pc += 1;
            }
        }
        Self {
            entries,
            immediates,
            bases,
        }
    }

    fn at(&self, pc: u32) -> Entry {
        self.entries
            .get(pc as usize)
            .copied()
            .unwrap_or(Entry::Ordinary(0))
    }

    fn immediate(&self, pc: u32) -> Option<Word> {
        match self.at(pc) {
            Entry::Push { index, .. } => {
                let base = self.bases[pc as usize / REGION] as usize;
                Some(self.immediates[base + index as usize])
            }
            _ => None,
        }
    }
}

// Nearby PCs share a timestamp page. The current page needs no hash
// lookup, and snapshots allocate only pages containing prior touches.
const PAGE: usize = 16;
type PageKey = (u32, u32);

#[derive(Default)]
pub(super) struct Times {
    pages: Vec<[u64; PAGE]>,
    slots: HashMap<PageKey, usize>,
    recent: (PageKey, usize),
}

impl Times {
    fn slot(&mut self, id: u32, pc: u32) -> &mut u64 {
        let key = (id, pc / PAGE as u32);
        if self.recent.0 != key {
            let page = *self.slots.entry(key).or_insert_with(|| {
                self.pages.push([0; PAGE]);
                self.pages.len() - 1
            });
            self.recent = (key, page);
        }
        &mut self.pages[self.recent.1][pc as usize % PAGE]
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.pages
            .iter()
            .flatten()
            .filter(|&&time| time != 0)
            .count()
    }
}

impl Images {
    fn decoded(&self, id: u32) -> &Index {
        if id <= self.base {
            match &self.recent_code {
                Some((cached, code)) if *cached == id => code,
                _ => &self.prior_code[&id],
            }
        } else {
            self.entries[self.index(id)]
                .decoded
                .as_deref()
                .expect("unsealed code image")
        }
    }

    // The same image is normally active for a whole frame. Hash its ID
    // only on a change, both when capturing and replaying an old image.
    fn access_code(&mut self, id: u32) -> &Index {
        if id <= self.base {
            if self
                .recent_code
                .as_ref()
                .is_none_or(|(cached, _)| *cached != id)
            {
                self.recent_code = Some((id, Arc::clone(&self.prior_code[&id])));
            }
        } else if let Some(recording) = &mut self.recording
            && id <= recording.start.base
            && recording.last_code != id
        {
            recording.start.prior_code.entry(id).or_insert_with(|| {
                let image = &self.entries[(id - 1) as usize];
                Arc::clone(image.decoded.as_ref().expect("unsealed code image"))
            });
            recording.last_code = id;
        }
        self.decoded(id)
    }

    pub(crate) fn probe_instruction(&mut self, id: u32, pc: u32) -> (u8, bool) {
        let code = self.access_code(id);
        (code.at(pc).opcode(), pc as usize >= code.entries.len())
    }

    pub(crate) fn probe_jump(&mut self, id: u32, pc: u32) -> bool {
        matches!(self.access_code(id).at(pc), Entry::Ordinary(0x5b))
    }

    pub(crate) fn touch_instruction(&mut self, id: u32, pc: u32, time: u64) -> (u64, u8) {
        let opcode = self.access_code(id).at(pc).opcode();
        let last = self.instruction_times.slot(id, pc);
        assert!(*last < time, "non-increasing instruction timestamp");
        let previous = std::mem::replace(last, time);
        // Cold PCs already have the right replay time. Images created during
        // this transaction are sealed again with the same absolute IDs.
        if previous != 0
            && previous >> 40 != time >> 40
            && let Some(recording) = &mut self.recording
            && id <= recording.start.base
        {
            *recording.start.instruction_times.slot(id, pc) = previous;
        }
        (previous, opcode)
    }

    pub(crate) fn immediate(&self, id: u32, pc: u32) -> Word {
        self.decoded(id)
            .immediate(pc)
            .expect("expected PUSH1..PUSH32")
    }

    pub(crate) fn drain_instructions(
        &mut self,
        mut f: impl FnMut(u32, u32, u64, u8, Option<Word>),
    ) {
        let Times { pages, slots, .. } = std::mem::take(&mut self.instruction_times);
        let mut order: Vec<_> = slots.into_iter().collect();
        order.sort_unstable_by_key(|&(key, _)| key);
        for ((id, page), slot) in order {
            let code = self.decoded(id);
            for (offset, &time) in pages[slot].iter().enumerate() {
                if time != 0 {
                    let pc = page * PAGE as u32 + offset as u32;
                    f(id, pc, time, code.at(pc).opcode(), code.immediate(pc));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Coordinator,
        code::history::{allocate, last_access, publish},
    };
    use rcs::dsl::build::U;

    const TX: u64 = 1 << 40;

    fn seal(s: &mut Coordinator, t: u64, hash: u64, bytes: &[u8], first_mask: u32) -> u32 {
        let id = allocate(s);
        for (i, chunk) in bytes.chunks(32).enumerate() {
            let mut buf = [0; 32];
            buf[..chunk.len()].copy_from_slice(chunk);
            let data = U::<256>::from_words(std::array::from_fn(|i| {
                u64::from_le_bytes(buf[i * 8..i * 8 + 8].try_into().unwrap())
            }));
            let mask = if i == 0 { first_mask } else { 0 };
            publish(s, id, i as u32 + 1, t + i as u64, data, mask);
        }
        publish(
            s,
            id,
            0,
            t + bytes.len().div_ceil(32) as u64,
            U::from_words([hash, 0, 0, 0]),
            bytes.len() as u32,
        );
        id
    }

    #[test]
    fn all_push_widths_and_truncations_across_word_boundaries() {
        for width in 1usize..=32 {
            for available in 0..=width {
                let mut block = Coordinator::default();
                let mut code = vec![0x5f; 29];
                let opcode = 0x5f + width as u8;
                code.push(opcode);
                let mut stack = [0; 32];
                for i in 0..available {
                    let byte = if i == 0 { 0x5b } else { i as u8 };
                    code.push(byte);
                    stack[32 - width + i] = byte;
                }
                let expected: Word = std::array::from_fn(|i| {
                    u64::from_be_bytes(stack[24 - 8 * i..32 - 8 * i].try_into().unwrap())
                });
                let id = seal(&mut block, 1, 1, &code, 0);
                let images = &mut block.images;
                assert_eq!(images.touch_instruction(id, 28, 4), (0, 0x5f));
                assert_eq!(images.touch_instruction(id, 29, 5), (0, opcode));
                assert_eq!(images.immediate(id, 29), expected);
                assert!(!images.probe_jump(id, 30));
                assert_eq!(images.touch_instruction(id, 30 + width as u32, 6), (0, 0));
            }
        }
    }

    #[test]
    fn replay_shares_code_and_preserves_only_prior_reads() {
        let mut block = Coordinator::default();
        let bytes = [0x61, 0x5b, 0x7f, 0x5b];
        let id = seal(&mut block, TX, 1, &bytes, 8);
        let empty = seal(&mut block, TX + 2, 2, &[], 0);
        let probe = seal(&mut block, TX + 3, 3, &[0x5b], 1);
        let unused = seal(&mut block, TX + 5, 4, &[1], 0);
        assert_eq!(block.images.touch_instruction(id, 0, TX + 7), (0, 0x61));
        let run = |s: &mut Coordinator| {
            let t = 2 * TX;
            assert!(s.images.probe_jump(probe, 0));
            assert!(!s.images.probe_jump(id, 1));
            assert!(s.images.probe_jump(id, 3));
            assert!(!s.images.probe_jump(empty, 0));
            assert!(!s.images.probe_jump(empty, u32::MAX));
            assert_eq!(s.images.touch_instruction(empty, u32::MAX, t), (0, 0));
            assert_eq!(s.images.touch_instruction(empty, 0, t + 1), (0, 0));
            assert_eq!(s.images.touch_instruction(id, 3, t + 2), (0, 0x5b));
            assert_eq!(s.images.touch_instruction(id, 0, t + 3), (TX + 7, 0x61));
            assert_eq!(s.images.immediate(id, 0), [0x5b7f, 0, 0, 0]);
            let duplicate = seal(s, t + 4, 1, &bytes, 8);
            assert_eq!(duplicate, unused + 1);
            assert_eq!(s.images.touch_instruction(duplicate, 0, t + 6), (0, 0x61));
            assert_eq!(s.images.touch_instruction(id, 0, t + 7), (t + 3, 0x61));
        };
        block.images.begin_recording();
        run(&mut block);
        let seed = block.images.finish_recording();
        assert!(seed.prior.is_empty() && seed.entries.is_empty());
        assert_eq!(seed.prior_code.len(), 3);
        assert_eq!(seed.instruction_times.len(), 1);
        assert!(Arc::ptr_eq(
            &seed.prior_code[&id],
            block.images.entries[0].decoded.as_ref().unwrap()
        ));

        // The serial postlude can close before a replay starts.
        let duplicate = unused + 1;
        block.images.begin_recording();
        assert_eq!(
            block.images.touch_instruction(duplicate, 0, 3 * TX),
            (2 * TX + 6, 0x61)
        );
        let mut next = block.images.finish_recording();
        let mut rows = Vec::new();
        block
            .images
            .drain_instructions(|id, pc, time, op, push| rows.push((id, pc, time, op, push)));
        let push = Some([0x5b7f, 0, 0, 0]);
        assert_eq!(
            rows,
            [
                (id, 0, 2 * TX + 7, 0x61, push),
                (id, 3, 2 * TX + 2, 0x5b, None),
                (empty, 0, 2 * TX + 1, 0, None),
                (empty, u32::MAX, 2 * TX, 0, None),
                (duplicate, 0, 3 * TX, 0x61, push),
            ]
        );
        block
            .images
            .drain_instructions(|_, _, _, _, _| panic!("already drained"));
        let (time, _, mask) = last_access(&mut block, id, 1);
        assert_eq!((time, mask), (TX, 8));
        assert_eq!(
            next.touch_instruction(duplicate, 0, 3 * TX),
            (2 * TX + 6, 0x61)
        );
        run(&mut Coordinator {
            images: seed,
            ..Default::default()
        });
    }

    #[test]
    #[should_panic(expected = "instruction fetch inside PUSH data")]
    fn payload_is_not_an_opcode() {
        let mut block = Coordinator::default();
        let id = seal(&mut block, 1, 1, &[0x60, 0x5b], 0);
        block.images.touch_instruction(id, 1, 3);
    }

    #[test]
    fn compact_push_offsets_and_probe_only_replay() {
        // More than 2^16 PUSH instructions. A PUSH3 straddles the first
        // region boundary, so the next region starts with two data bytes.
        let mut bytes = [0x60, 0x11].repeat(REGION / 2);
        bytes.extend([0x60, 0x22].repeat(REGION / 2));
        bytes[REGION - 2..REGION].copy_from_slice(&[0x62, 0x5b]);
        bytes.extend([0x60, 0x33, 0x61, 0xab, 0xcd, 0x00]);
        let mut block = Coordinator::default();
        let id = seal(&mut block, 1, 1, &bytes, 0);
        let check = |images: &mut Images| {
            for (pc, op, value) in [
                (0, 0x60, 0x11),
                (REGION - 2, 0x62, 0x5b6022),
                (REGION + 2, 0x60, 0x22),
                (2 * REGION, 0x60, 0x33),
                (2 * REGION + 2, 0x61, 0xabcd),
            ] {
                assert_eq!(images.probe_instruction(id, pc as u32), (op, false));
                assert_eq!(images.immediate(id, pc as u32), [value, 0, 0, 0]);
            }
            let end = bytes.len() as u32;
            assert_eq!(images.probe_instruction(id, end - 1), (0, false));
            assert_eq!(images.probe_instruction(id, end), (0, true));
            assert!(!images.probe_jump(id, REGION as u32 - 1));
            assert_eq!(images.instruction_times.len(), 0);
        };
        block.images.begin_recording();
        check(&mut block.images);
        check(&mut block.images.finish_recording());
    }

    #[test]
    fn interleaved_timestamp_pages_match_per_pc_history() {
        let mut block = Coordinator::default();
        let a = seal(&mut block, 1, 1, &[1; 64], 0);
        let b = seal(&mut block, 4, 2, &[2; 64], 0);
        let keys = [
            (b, 63),
            (a, 16),
            (a, 15),
            (b, 16),
            (a, 17),
            (a, u32::MAX),
            (a, 0),
            (a, 31),
            (a, 32),
            (b, 0),
            (a, 16),
            (b, 16),
        ];
        let run = |images: &mut Images, tx: u64, times: &mut std::collections::BTreeMap<_, _>| {
            for (i, (id, pc)) in keys.into_iter().enumerate() {
                let time = tx * TX + i as u64;
                let previous = times.insert((id, pc), time).unwrap_or_default();
                let op = if pc == u32::MAX { 0 } else { id as u8 };
                assert_eq!(images.touch_instruction(id, pc, time), (previous, op));
            }
        };
        let mut times = std::collections::BTreeMap::new();
        run(&mut block.images, 1, &mut times);
        let mut prior = times.clone();
        block.images.begin_recording();
        run(&mut block.images, 2, &mut times);
        let mut replay = block.images.finish_recording();
        run(&mut replay, 2, &mut prior);
        for images in [&mut block.images, &mut replay] {
            let mut actual = Vec::new();
            images.drain_instructions(|id, pc, time, _, _| actual.push(((id, pc), time)));
            assert_eq!(
                actual,
                times
                    .iter()
                    .map(|(&key, &time)| (key, time))
                    .collect::<Vec<_>>()
            );
        }
    }
}
