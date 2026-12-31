//! Load and copy loops with matched gas, memory expansion and call overhead.
use super::{Address, GAS_RESERVE, Prestate, Work, finish_loop};

const ITEMS: usize = 512;
const ROUNDS: usize = 384;
const SIZE: u16 = 672;
const SEED: &[u8] = &[0x61, 2, 160, 0x5f, 0x5f, 0x37]; // CALLDATACOPY(0, 0, 672)
const SEED_GAS: u64 = 7 + 3 + 3 * 21 + 3 * 21;

pub fn payload() -> [u8; SIZE as usize] {
    std::array::from_fn(|i| (1 + (i * 39 + i / 7) % 255) as u8)
}

#[derive(Clone, Copy)]
enum Access {
    Load(u16),
    Sweep,
    Max,
    Copy { len: u16, src: u16, dst: u16 },
}

pub struct Sample {
    opcode: u8,
    access: Access,
    rounds: usize,
    // None reads directly from a signed root transaction. A short view leaves
    // nonzero data immediately after its logical end in the parent's memory.
    input_len: Option<u16>,
}

pub fn cases() -> Vec<(String, Sample)> {
    let mut cases = Vec::new();
    let mut load = |prefix: &str, offset: &str, rounds, input_len: Option<u16>| {
        let access = match offset {
            "max" => Access::Max,
            "vary" => Access::Sweep,
            value => Access::Load(value.parse().unwrap()),
        };
        for (op, opcode) in [("cd", 0x35), ("ml", 0x51)] {
            if opcode == 0x51 && (input_len.is_none() || offset == "max") {
                continue;
            }
            let mut name = format!("{prefix}{op}-{offset}");
            if rounds != ROUNDS {
                name.push_str(&format!("-{rounds}"));
            }
            cases.push((
                name,
                Sample {
                    opcode,
                    access,
                    rounds,
                    input_len,
                },
            ));
        }
    };
    for offset in ["352", "356", "353", "383", "640", "644", "672", "vary"] {
        load("", offset, ROUNDS, Some(SIZE));
    }
    for rounds in [288, 576] {
        for offset in ["356", "vary", "352"] {
            load("", offset, rounds, Some(SIZE));
        }
    }
    for offset in ["630", "636", "640", "644", "660", "661", "max"] {
        load("tail-", offset, ROUNDS, Some(661));
    }
    for offset in ["347", "351", "641", "650", "672", "max"] {
        load("root-", offset, ROUNDS, None);
    }
    // Keep the same loop body while increasing each block to about 12 MGas.
    for offset in ["352", "356"] {
        load("", offset, 2906, Some(SIZE));
    }
    load("tail-", "630", 2906, Some(661));
    // Same pushes, stack height and gas as a load, without a data access.
    for (name, access) in [("not-352", Access::Load(352)), ("not-vary", Access::Sweep)] {
        cases.push((
            name.into(),
            Sample {
                opcode: 0x19,
                access,
                rounds: ROUNDS,
                input_len: Some(SIZE),
            },
        ));
    }
    let mut copy = |op: &str, len: u16, a: u16, dst: u16, rounds| {
        let (opcode, src, input_len) = match op {
            "tail-cc" => (0x37, 662 - len, 661), // one byte short
            "pad" => (0x37, SIZE, SIZE),
            "cc" => (0x37, 352 + a, SIZE),
            "rt" => (0x3e, 352 + a, SIZE),
            "mc" => (0x5e, 352 + a, SIZE),
            _ => unreachable!(),
        };
        assert!(dst + len <= src && (src + len <= SIZE || op == "pad"));
        let access = Access::Copy { len, src, dst };
        let mut name = if a < 10 {
            format!("{op}-{len}-{a}{dst}")
        } else {
            format!("{op}-{len}-{a}x{dst}")
        };
        if rounds != ROUNDS {
            name.push_str(&format!("-{rounds}"));
        }
        cases.push((
            name,
            Sample {
                opcode,
                access,
                rounds,
                input_len: Some(input_len),
            },
        ));
    };
    let sizes = [32, 64, 128, 256];
    for (a, dst) in [(0, 0), (1, 0), (0, 1), (1, 1), (2, 1)] {
        for len in sizes {
            for op in ["cc", "rt", "mc"] {
                copy(op, len, a, dst, ROUNDS);
            }
        }
    }
    for len in sizes {
        for op in ["tail-cc", "pad"] {
            copy(op, len, 0, 0, ROUNDS);
        }
    }
    // Two fragments can straddle different source words. At 127 bytes
    // destination lane 1 ends exactly on a boundary, lane 2 needs both ends.
    for (len, a, dst) in [
        (2, 1, 31),
        (31, 2, 31),
        (127, 2, 1),
        (127, 3, 2),
        (129, 2, 1),
    ] {
        for op in ["cc", "rt", "mc"] {
            copy(op, len, a, dst, ROUNDS);
        }
    }
    for op in ["cc", "rt", "mc"] {
        copy(op, 0, 0, 0, ROUNDS);
        copy(op, 32, 2, 1, 1554);
        copy(op, 128, 0, 0, 972);
        copy(op, 128, 2, 1, 972);
    }
    // Change only the trip count to distinguish the cost of an aligned
    // word from a jump in the size of the packed proof domain.
    for rounds in [288, 576, 1554] {
        for op in ["cc", "rt", "mc"] {
            copy(op, 32, 0, 0, rounds);
        }
    }
    // Exercise two crossing bytes, a whole word between two fragments,
    // and a longer run of the latter geometry at the same per-copy gas.
    for op in ["cc", "rt", "mc"] {
        copy(op, 2, 31, 31, ROUNDS);
        copy(op, 35, 31, 30, ROUNDS);
        copy(op, 64, 2, 1, 1295);
    }
    cases
}

impl Sample {
    pub fn nested(&self) -> bool {
        self.input_len.is_some()
    }

    pub fn install(&self, state: &mut Prestate, child: Address) -> Work {
        let mut code = SEED.to_vec();
        let (setup, fee) = match self.access {
            Access::Load(_) | Access::Sweep | Access::Max => {
                // Pay for all MLOAD addresses, including the first word after the input.
                code.extend([0x5f, 0x61, 2, 192, 0x52]);
                (15, 8)
            }
            Access::Copy { len, .. } => {
                // All three loops call identity once to seed the same return buffer.
                code.extend([
                    0x5f, 0x5f, 0x61, 2, 160, 0x5f, 0x60, 4, 0x5a, 0xfa, 0x15, 0x5f, 0x57,
                ]);
                (129 + 15 + 3 * 21, 12 + 3 * u64::from(len).div_ceil(32))
            }
        };
        let target = u8::try_from(code.len()).unwrap();
        code.push(0x5b);
        for i in 0..ITEMS {
            match self.access {
                Access::Max => {
                    code.push(0x7f);
                    code.extend([0xff; 32]);
                }
                Access::Load(at) => {
                    code.push(0x61);
                    code.extend(at.to_be_bytes());
                }
                Access::Sweep => {
                    let at = (i * 277 % 641) as u16;
                    code.push(0x61);
                    code.extend(at.to_be_bytes());
                }
                Access::Copy { len, src, dst } => {
                    for arg in [len, src, dst] {
                        code.push(0x61);
                        code.extend(arg.to_be_bytes());
                    }
                }
            }
            code.push(self.opcode);
            if !matches!(self.access, Access::Copy { .. }) {
                code.push(0x50);
            }
        }
        finish_loop(&mut code, target);
        let mut used = SEED_GAS + setup + (ITEMS as u64 * fee + 22) * self.rounds as u64;
        if let Some(len) = self.input_len {
            state.install(child, &code);
            // Give the child precisely the reserve assumed by finish_loop.
            let gas = u32::try_from(used + GAS_RESERVE).unwrap();
            assert!(gas < 1 << 24);
            code = SEED.to_vec();
            code.extend([0x5f, 0x5f, 0x61]);
            code.extend(len.to_be_bytes());
            code.extend([0x5f, 0x73]);
            code.extend(child.as_slice());
            code.push(0x62);
            code.extend(&gas.to_be_bytes()[1..]);
            code.extend([0xfa, 0x15, 0x5f, 0x57, 0]); // fail if STATICCALL failed
            used += SEED_GAS + 2600 + 30;
        }
        used += 21_000 + 16 * u64::from(SIZE);
        Work {
            code,
            used,
            repeats: self.rounds,
            events: self.rounds * ITEMS,
            selected: 0,
        }
    }
}

#[test]
fn matched_loops_have_equal_gas_and_event_counts() {
    let mut costs = std::collections::BTreeMap::new();
    for (name, sample) in cases() {
        let mut state = Prestate::new();
        let work = sample.install(&mut state, Address::repeat_byte(0x21));
        if sample.rounds > 576 {
            assert!(work.used.abs_diff(12_000_000) < 4_000);
        }
        assert!(work.code.len() <= 24_576 && state.codes.values().all(|c| c.len() <= 24_576));
        assert!(costs.insert(name, (work.used, work.events)).is_none());
    }
    for (name, cost) in &costs {
        if let Some(offset) = name
            .strip_prefix("ml-")
            .or_else(|| name.strip_prefix("not-"))
        {
            assert_eq!(*cost, costs[&format!("cd-{offset}")]);
        } else if let Some(offset) = name.strip_prefix("tail-ml-") {
            assert_eq!(*cost, costs[&format!("tail-cd-{offset}")]);
        } else if let Some(spec) = name.strip_prefix("mc-") {
            assert_eq!(*cost, costs[&format!("cc-{spec}")]);
            assert_eq!(*cost, costs[&format!("rt-{spec}")]);
        }
    }
}
