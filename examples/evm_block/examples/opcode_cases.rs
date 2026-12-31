//! Signed Osaka blocks for measuring opcode costs at about 12 million gas.
//!
//! Run cargo run --release --example opcode_cases -- OUTPUT_DIR in the
//! block example crate after witness generation. Use a new or empty directory.
//! Each row in the cases file gives a stem, parent hash, child hash and a dash.
//! Pass the hashes, STEM.rlp, STEM.json and the dash to the proof benchmark.
//!
//! The manifest counts code bytes with transaction multiplicity. Events count
//! the named operations or pairs, excluding setup, loop control, system calls
//! and helper reads. All of these still contribute to the proof. Selected counts
//! taken JUMPI, aligned memory operations, two-word calldata reads, warm
//! storage accesses or warm empty calls. See the opcode gas report for the mainnet sample.
//!
//! The CODECOPY pair reads 64 bytes at offset 0 or 4 into aligned memory.
//! MSTORE8 cycles through all byte lanes of an already allocated word.
//! Both IDENTITY cases pass 96 bytes. Only identity-96-return copies the
//! result into the caller's memory.
//!
//! Append --shift-sweep after OUTPUT_DIR to generate only the matched ADD
//! and SHL mixtures. Events count ADD plus SHL, selected counts SHL alone.
//! Use --transfers instead for plain payments without contract execution.
//! Each payment counts as one event. System calls remain in every block.
//!
//! With --push-payments the first call runs a PUSH and POP loop. Each
//! following payment displaces six iterations at constant block gas.
//! Events count payload pairs only. The final transfer-type2 control
//! repeats the payment-only block and uses its original event count.
//!
//! Use --dense-mul for one long call with a running product. The ADD
//! and POP references keep its event count, so they spend less gas.
//!
//! Use --memory-growth for four matched blocks in which every word access
//! grows memory. The default mstore-growth workload mixes both growth states.
//! Use --memory-steps for four- and five-word increments. These cases
//! alternate aligned and crossing addresses, with the same gas per block
//! to within 0.05%. Event counts differ because larger steps cost more.
//!
//! Use --data-windows for smaller matched load and copy blocks. A single
//! transaction runs a fixed number of events, usually 384 × 512. Nested
//! cases include both the caller and the callee in the code byte count.
#[path = "support/data_windows.rs"]
mod data_windows;
#[path = "../fixtures.rs"]
mod fixtures;

use alloy_primitives::{Address, B256, U256, keccak256};
use alloy_rlp::encode;
use alloy_trie::root::storage_root_unhashed;
use fixtures::{Header, MINER, Prestate, fixture_sender, list, nodes, signed, typed};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

const TXS: usize = 120;
const TARGET_TX_GAS: u64 = 100_000;
const GAS_RESERVE: u64 = 10_000;

// Does the nth element fall in a subset of size k in a population of m?
// The phase offsets spread partial periods across successive transactions.
fn sample(n: usize, k: usize, m: usize) -> bool {
    let n = n as u64;
    let k = k as u64;
    (n + 1) * k / m as u64 != n * k / m as u64
}

struct Work {
    code: Vec<u8>,
    used: u64,
    repeats: usize,
    events: usize,
    selected: usize,
}

// One complete stack or arithmetic recipe. Helpers supply the operands
// and discard results to keep a constant stack height at each iteration.
#[derive(Clone, Copy)]
enum Body {
    Push(usize),
    Dup(usize),
    Swap(usize),
    Accumulate(u8),
    ShiftMix(usize),
    Binary(u8),
    Unary(u8),
    Read(u8),
    Memory { load: bool, aligned: Option<bool> },
    StoreByte,
    Jump(bool),
    Literal(&'static [u8], u64),
    Calldata,
    Mulmod,
}

fn body(name: &str) -> Body {
    use Body::*;
    let depth = |prefix: &str| {
        name.trim_end_matches("-pop")
            .strip_prefix(prefix)
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    match name {
        s if s.starts_with("push") => Push(depth("push")),
        s if s.starts_with("dup") => Dup(depth("dup")),
        s if s.starts_with("swap") => Swap(depth("swap")),
        "jumpdest" => Literal(&[0x5b], 1),
        "jump" | "jumpi" => Jump(name == "jumpi"),
        "iszero" => Unary(0x15),
        "not" => Unary(0x19),
        "add" => Accumulate(1),
        "sub" => Accumulate(3),
        "lt" => Accumulate(0x10),
        "gt" => Accumulate(0x11),
        "slt" => Accumulate(0x12),
        "sgt" => Accumulate(0x13),
        "eq" => Accumulate(0x14),
        "and" => Accumulate(0x16),
        "or" => Accumulate(0x17),
        "xor" => Accumulate(0x18),
        "shl" => Accumulate(0x1b),
        s if s.starts_with("shl-") => ShiftMix(s[4..].parse().unwrap()),
        "shr" => Accumulate(0x1c),
        "sar" => Accumulate(0x1d),
        "mul" => Binary(2),
        "div" => Binary(4),
        "mod" => Binary(6),
        "mulmod" => Mulmod,
        "signextend" => Literal(&[0x60, 0xe3, 0x60, 0, 0x0b, 0x50], 13),
        "exp" => Literal(&[0x60, 7, 0x60, 3, 0x0a, 0x50], 68),
        "keccak64" => Literal(&[0x60, 64, 0x60, 0, 0x20, 0x50], 50),
        "calldataload-empty" => Literal(&[0x60, 0, 0x35, 0x50], 8),
        "calldataload" => Calldata,
        "calldatacopy" => Literal(&[0x60, 64, 0x5f, 0x5f, 0x37], 16),
        "codecopy" => Literal(&[0x60, 64, 0x60, 0, 0x5f, 0x39], 17),
        "codecopy-cross" => Literal(&[0x60, 64, 0x60, 4, 0x5f, 0x39], 17),
        "mstore8" => StoreByte,
        "address-pop" => Read(0x30),
        "caller-pop" => Read(0x33),
        "callvalue-pop" => Read(0x34),
        "calldatasize-pop" => Read(0x36),
        "gasprice-pop" => Read(0x3a),
        "returndatasize-pop" => Read(0x3d),
        "number-pop" => Read(0x43),
        "gaslimit-pop" => Read(0x45),
        "basefee-pop" => Read(0x48),
        "blobbasefee-pop" => Read(0x4a),
        "gas-pop" => Read(0x5a),
        "mload" | "mstore" | "mload-aligned" | "mstore-aligned" | "mload-cross"
        | "mstore-cross" => Memory {
            load: name.starts_with("mload"),
            aligned: name.split_once('-').map(|(_, s)| s == "aligned"),
        },
        _ => unreachable!("unknown case {name}"),
    }
}

fn calldata(name: &str) -> &'static [u8] {
    match name {
        "calldataload" | "calldatacopy" | "calldatasize-pop" => &[0x24; 64],
        "transfer-data" => &[0x24; 128],
        _ => &[],
    }
}

impl Body {
    // Gas per payload event, number of extra persistent stack words.
    fn cost(self) -> (u64, usize) {
        use Body::*;
        match self {
            Push(0) | Read(_) => (4, 0),
            Push(_) => (5, 0),
            Dup(d) => (5, d - 1),
            Swap(d) => (3, d),
            Accumulate(_) | ShiftMix(_) => (6, 1),
            Unary(_) => (3, 1),
            Binary(_) => (13, 0),
            Mulmod => (19, 0),
            Jump(false) => (12, 0),
            Jump(true) => (17, 0),
            Calldata | Memory { load: true, .. } => (8, 0),
            Memory { load: false, .. } | StoreByte => (9, 0),
            Literal(_, cost) => (cost, 0),
        }
    }

    fn append(self, code: &mut Vec<u8>, j: usize) -> bool {
        use Body::*;
        let x = (j.wrapping_mul(73) % 255 + 1) as u8;
        match self {
            Push(width) => {
                code.push(0x5f + width as u8);
                match width {
                    0 => {}
                    1 => code.push(x),
                    2 => code.extend([x, x.rotate_left(5)]),
                    4 => code.extend([x, 0x5b, 0x60, x.rotate_left(5)]),
                    _ => code.extend((0..width).map(|i| x.wrapping_add(i as u8))),
                }
                code.push(0x50);
            }
            Dup(d) => code.extend([0x7f + d as u8, 0x50]),
            Swap(d) => code.push(0x8f + d as u8),
            Accumulate(op) => code.extend([0x60, x, op]),
            ShiftMix(percent) => {
                // The same permutation of each hundred positions in every
                // case makes each new selection a superset of the previous.
                let selected = j * 37 % 100 < percent;
                code.extend([0x60, x, if selected { 0x1b } else { 0x01 }]);
                return selected;
            }
            Binary(op) => code.extend([0x60, x, 0x60, 0xe3, op, 0x50]),
            Mulmod => code.extend([0x60, 97, 0x60, x, 0x60, 0xe3, 0x09, 0x50]),
            Unary(op) => code.push(op),
            Read(op) => code.extend([op, 0x50]),
            StoreByte => code.extend([0x60, x, 0x60, (j % 32) as u8, 0x53]),
            Literal(bytes, _) => code.extend(bytes),
            Jump(conditional) => {
                let take = conditional && sample(j, 465_337, 974_765);
                if conditional {
                    code.extend([0x60, u8::from(take)]);
                }
                let target = u16::try_from(code.len() + 4).unwrap();
                code.push(0x61);
                code.extend(target.to_be_bytes());
                code.extend([if conditional { 0x57 } else { 0x56 }, 0x5b]);
                return take;
            }
            Calldata => {
                // Match the observed read shapes. A word starting at the last
                // byte uses a single backing word. Missing bytes are padded.
                let phase = j as u64 * 117_705 % 139_459;
                let offset = if phase < 117_705 {
                    4
                } else if phase < 139_398 {
                    63
                } else {
                    64
                };
                code.extend([0x60, offset, 0x35, 0x50]);
                return offset == 4;
            }
            Memory { load, aligned } => {
                let aligned = aligned.unwrap_or_else(|| {
                    if load {
                        sample(j, 405_860, 443_265)
                    } else {
                        sample(j, 461_408, 561_232)
                    }
                });
                if !load {
                    code.extend([0x60, x]);
                }
                code.extend([0x60, u8::from(!aligned)]);
                if load {
                    code.extend([0x51, 0x50]);
                } else {
                    code.push(0x52);
                }
                return aligned;
            }
        }
        false
    }
}

// The loop carries a counter and any operands across the payload. Longer
// immediates need more iterations to keep the image within the code limit.
fn loop_body(name: &str, tx: usize) -> Work {
    let body = body(name);
    let (unit, depth) = body.cost();
    let repeats = match body {
        Body::Push(width) => 4.max(((width + 2) * 15_800).div_ceil(24_500)),
        _ => 4,
    } + tx % 2;
    let mut code = Vec::new();
    let extra = if matches!(body, Body::Memory { .. } | Body::StoreByte) {
        // Pre-expand both memory words once.
        code.extend([0x5f, 0x60, 32, 0x52]);
        14
    } else if matches!(
        name,
        "keccak64" | "calldatacopy" | "codecopy" | "codecopy-cross"
    ) {
        6
    } else {
        0
    };
    code.extend([0x60, repeats as u8, 0x5b]);
    let loop_pc = (code.len() - 1) as u8;
    // JUMPDEST, PUSH1, SWAP1, SUB, DUP1, PUSH1, JUMPI plus stack setup.
    let overhead = 26 + 5 * depth as u64;
    let fixed = 21_000 + 16 * calldata(name).len() as u64 + extra + 3 + repeats as u64 * overhead;
    let mut events = ((TARGET_TX_GAS - fixed) / (repeats as u64 * unit)) as usize;
    if matches!(body, Body::Swap(_)) {
        events &= !1;
    }
    for _ in 0..depth {
        code.extend([0x60, 0x2a]);
    }
    let mut selected = 0;
    for i in 0..events {
        selected += usize::from(body.append(&mut code, i + tx * 65_537));
    }
    code.extend(std::iter::repeat_n(0x50, depth));
    // The unreachable suffix distinguishes images without changing execution.
    code.extend([
        0x60, 1, 0x90, 3, 0x80, 0x60, loop_pc, 0x57, 0, 0x60, tx as u8,
    ]);
    Work {
        code,
        used: fixed + unit * (events * repeats) as u64,
        repeats,
        events: events * repeats,
        selected: selected * repeats,
    }
}

#[derive(Default)]
struct Slots {
    before: Vec<(B256, U256)>,
    after: Vec<(B256, U256)>,
}

fn storage(name: &str, tx: usize) -> (Work, Slots) {
    let mut code = vec![];
    let mut used = 21_000;
    let mut slots = Slots::default();
    let mut events = 0;
    let mut selected = 0;
    if name == "sload" {
        // The first 35 reads are cold in each transaction. Reuse 28 of
        // the 92 accounts in a second transaction, with fresh access lists.
        for j in 0..90 {
            let index = (j % 35 + 1) as u8;
            code.extend([0x60, index, 0x54, 0x50]);
            if j < 35 {
                let value = U256::from((tx + 1) * 71 + j);
                slots.before.push((B256::from(U256::from(index)), value));
            }
            used += 5 + if j < 35 { 2100 } else { 100 };
        }
        slots.after = slots.before.clone();
        events = 90;
        selected = 55;
    } else {
        let mut index = 0u8;
        // Distribute the six successful gross charges at the frequencies
        // observed on mainnet. No clears, refunds or reverted writes.
        for (charge, n) in [
            (2900, 726),
            (20000, 182),
            (22100, 76),
            (5000, 15),
            (2200, 4),
            (100, 515),
        ] {
            let count = (tx + 1) * n / TXS - tx * n / TXS;
            for _ in 0..count {
                let value = match charge {
                    2200 => 0,
                    100 | 2900 | 5000 => 2,
                    _ => 1,
                };
                // Key 1 has already changed to 2. Repeating that write costs 100.
                let key = if charge == 100 {
                    1
                } else {
                    index += 1;
                    index
                };
                let word = B256::from(U256::from(key));
                if matches!(charge, 2900 | 5000) {
                    slots.before.push((word, U256::from(1)));
                }
                if charge != 100 && value != 0 {
                    slots.after.push((word, U256::from(value)));
                }
                if matches!(charge, 2900 | 20000) {
                    code.extend([0x60, key, 0x54, 0x50]);
                    used += 2105;
                }
                code.extend([0x60, value, 0x60, key, 0x55]);
                used += 6 + charge;
                events += 1;
                selected += usize::from(matches!(charge, 100 | 2900 | 20000));
            }
        }
    }
    code.extend([0, 0x60, tx as u8]);
    (
        Work {
            code,
            used,
            repeats: 1,
            events,
            selected,
        },
        slots,
    )
}

// Match both the expansion frequency and the conditional alignment rates.
// The chosen step sizes approximate the average expansion charge. This
// workload runs twice as many transactions as the flat memory cases.
fn growing_stores(tx: usize) -> Work {
    let mut code = vec![0x5f, 0x60, 32, 0x52];
    let (mut words, mut expands, mut flat, mut aligned) = (2usize, 0usize, 0usize, 0usize);
    let events = 2539;
    for i in 0..events {
        let growth = sample(tx * events + i, 230173, 561232);
        let is_aligned = if growth {
            let is_aligned = sample(tx * 3011 + expands, 168452, 230173);
            words += 1 + usize::from(sample(expands, 112, 1000));
            expands += 1;
            is_aligned
        } else {
            let is_aligned = sample(tx * 3011 + flat, 292956, 331059);
            flat += 1;
            is_aligned
        };
        aligned += usize::from(is_aligned);
        let offset = if growth {
            32 * (words - 1) - usize::from(!is_aligned)
        } else {
            usize::from(!is_aligned)
        };
        code.extend([0x60, (i % 251) as u8, 0x61]);
        code.extend(u16::try_from(offset).unwrap().to_be_bytes());
        code.push(0x52);
    }
    code.extend([0, 0x60, tx as u8]);
    let expansion = 3 * words + words * words / 512;
    Work {
        code,
        used: (21_000 + 8 + events * 9 + expansion) as u64,
        repeats: 1,
        events,
        selected: aligned,
    }
}

const MEMORY_GROWTH: &[&str] = &[
    "mload-grow-aligned",
    "mload-grow-cross",
    "mstore-grow-aligned",
    "mstore-grow-cross",
];

const MEMORY_STEPS: &[&str] = &["mload-step4", "mload-step5", "mstore-step4", "mstore-step5"];

// The one-word cases start at two words so both alignments have the same
// extent. Moving the address back one byte crosses a word boundary.
// MSIZE supplies a changing store value for the same two gas as the load's POP.
fn growing_words(name: &str, tx: usize) -> Work {
    let load = name.starts_with("mload");
    let (step, events) = match name {
        "mload-step4" | "mstore-step4" => (4, 1286),
        "mload-step5" | "mstore-step5" => (5, 1045),
        _ => (1, 4078),
    };
    let mut code = Vec::with_capacity(6 * events + 3);
    let mut words = usize::from(step == 1);
    let mut selected = 0;
    for i in 0..events {
        if !load {
            code.push(0x59); // MSIZE
        }
        let aligned = if step == 1 {
            name.ends_with("-aligned")
        } else {
            (i + tx).is_multiple_of(2)
        };
        selected += usize::from(aligned);
        words += step;
        let offset = 32 * (words - 1) - usize::from(!aligned);
        code.push(0x62); // PUSH3
        code.extend(&(offset as u32).to_be_bytes()[1..]);
        if load {
            code.extend([0x51, 0x50]);
        } else {
            code.push(0x52);
        }
    }
    code.extend([0, 0x60, tx as u8]);
    Work {
        code,
        used: (21_000 + 8 * events + 3 * words + words * words / 512) as u64,
        repeats: 1,
        events,
        selected,
    }
}

// Standard BLS12-381 generators in the 64-byte coefficient format of EIP-2537.
fn generators() -> (Vec<u8>, Vec<u8>) {
    (
        const_hex::decode(concat!(
            "0000000000000000000000000000000017f1d3a73197d7942695638c4fa9ac0f",
            "c3688c4f9774b905a14e3a3f171bac586c55e83ff97a1aeffb3af00adb22c6bb",
            "0000000000000000000000000000000008b3f481e3aaa0f1a09e30ed741d8ae4",
            "fcf5e095d5d00af600db18cb2c04b3edd03cc744a2888ae40caa232946c5e7e1",
        ))
        .unwrap(),
        const_hex::decode(concat!(
            "00000000000000000000000000000000024aa2b2f08f0a91260805272dc51051",
            "c6e47ad4fa403b02b4510b647ae3d1770bac0326a805bbefd48056c8c121bdb8",
            "0000000000000000000000000000000013e02b6052719f607dacd3a088274f65",
            "596bd0d09920b61ab5da61bbdc7f5049334cf11213945d57e5ac7d055d042b7e",
            "000000000000000000000000000000000ce5d527727d6e118cc9cdc6da2e351a",
            "adfd9baa8cbdd3a76d429a695160d12c923ac9cc3baca289e193548608b82801",
            "000000000000000000000000000000000606c4a02ea734cc32acd2b02bc28b99",
            "cb3e287e85a763af267492ab572e99ab3f370d275cec1da1aaa9075ff05f79be",
        ))
        .unwrap(),
    )
}

// Each transaction uses a single precompile and checks every call for success.
// The mixed case and the IDENTITY control request no output copy.
fn precompile_calls(name: &str, tx: usize) -> Work {
    let (g1, g2) = generators();
    let copy_output = name == "identity-96-return";
    let address = if name != "precompile-mix" {
        4
    } else if tx < 18 {
        [3u8, 9, 11, 12, 13, 14, 15, 16, 17][tx % 9]
    } else {
        [1, 2, 4, 5, 6, 7][tx % 6]
    };
    let point = [
        U256::from(1).to_be_bytes::<32>(),
        U256::from(2).to_be_bytes::<32>(),
    ]
    .concat();
    let scalar = keccak256([tx as u8, 0x78]).to_vec();
    let (input, fee): (Vec<u8>, usize) = match address {
        1 => {
            let (key, _) = fixture_sender();
            let digest = keccak256([tx as u8, 0x44]);
            let (sig, parity) = key.sign_prehash_recoverable(digest.as_slice()).unwrap();
            let mut v = digest.to_vec();
            v.extend([0; 31]);
            v.push(27 + parity.to_byte());
            v.extend(sig.to_bytes());
            (v, 3000)
        }
        2 => (scalar, 72),
        3 => (scalar.repeat(2), 840),
        4 => (scalar.repeat(3), 24),
        5 => {
            let mut v = vec![0; 96];
            v[31] = 1;
            v[63] = 3;
            v[95] = 1;
            v.extend([3, 1, 0, 1, 97]);
            (v, 500)
        }
        6 => (point.repeat(2), 150),
        7 => ([point, scalar].concat(), 6000),
        9 => {
            let mut v = vec![0; 213];
            v[3] = 12;
            v[4..36].copy_from_slice(&scalar);
            v[68..100].copy_from_slice(&scalar);
            v[196] = 32;
            v[212] = 1;
            (v, 12)
        }
        11 => (g1.repeat(2), 375),
        12 => ([g1, scalar].concat(), 12000),
        13 => (g2.repeat(2), 600),
        14 => ([g2, scalar].concat(), 22500),
        15 => ([g1, g2].concat(), 70300),
        16 => {
            let mut v = vec![0; 64];
            v[63] = 7;
            (v, 5500)
        }
        17 => {
            let mut v = vec![0; 128];
            v[63] = 7;
            v[127] = 3;
            (v, 23800)
        }
        _ => unreachable!(),
    };
    let mut code = Vec::new();
    for (i, word) in input.chunks(32).enumerate() {
        code.push(0x7f);
        code.extend(word);
        code.resize(code.len() + 32 - word.len(), 0);
        code.push(0x61);
        code.extend(((32 * i) as u16).to_be_bytes());
        code.push(0x52);
    }
    let words = input.len().div_ceil(32);
    // Two PUSHes, one MSTORE and expansion for each word of input.
    let fixed = 21_000 + 12 * words + words * words / 512;
    // Warm STATICCALL (100), argument pushes, GAS and the success check.
    // Requesting the full result replaces one PUSH0 with PUSH1. IDENTITY
    // writes back into its input, leaving the next call's bytes unchanged.
    let unit = 129 + fee + usize::from(copy_output);
    let events = (TARGET_TX_GAS as usize - fixed + unit / 2) / unit;
    for _ in 0..events {
        if copy_output {
            code.extend([0x60, u8::try_from(input.len()).unwrap()]);
        } else {
            code.push(0x5f);
        }
        code.extend([0x5f, 0x61]);
        code.extend((input.len() as u16).to_be_bytes());
        // On failure JUMPI attempts to jump to the PUSH32 at zero and faults.
        code.extend([0x5f, 0x60, address, 0x5a, 0xfa, 0x15, 0x5f, 0x57]);
    }
    code.extend([0, 0x60, tx as u8]);
    Work {
        code,
        used: (fixed + events * unit) as u64,
        repeats: 1,
        events,
        selected: 0,
    }
}

fn empty_call(name: &str, tx: usize) -> Work {
    let (op, zeros) = match name {
        "call-empty" => (0xf1, 5),
        "callcode-empty" => (0xf2, 5),
        "delegatecall-empty" => (0xf4, 4),
        "staticcall-empty" => (0xfa, 4),
        _ => unreachable!(),
    };
    let mut code = vec![];
    // Zero gas and value. The address is absent from the initial state.
    // The first access costs 2,600 gas. Later accesses cost 100.
    let unit = 100 + 2 * zeros + 3 + 2 + 2;
    let events = (TARGET_TX_GAS as usize - 21_000 - 2500) / unit;
    for _ in 0..events {
        code.extend(std::iter::repeat_n(0x5f, zeros));
        code.extend([0x60, 0x1f, 0x5f, op, 0x50]);
    }
    code.extend([0, 0x60, tx as u8]);
    Work {
        code,
        used: (21000 + 2500 + events * unit) as u64,
        repeats: 1,
        events,
        selected: events - 1,
    }
}

const TRANSFERS: &[&str] = &["transfer-legacy", "transfer-type2", "transfer-data"];

fn transfer_gas(name: &str) -> u64 {
    // Empty destination code and no access list. For nonempty data the
    // Osaka floor binds at ten gas per token. Each input byte is nonzero.
    assert!(calldata(name).iter().all(|&x| x != 0));
    21_000 + 40 * calldata(name).len() as u64
}

const PUSH_PAYMENTS: &[&str] = &[
    "push1-pay-000",
    "push1-pay-142",
    "push1-pay-285",
    "push1-pay-428",
    "push1-pay-569",
    "push0-pay-000",
    "push2-pay-000",
    "push32-pay-000",
    "transfer-type2",
];

fn push_payments(name: &str) -> Option<(usize, usize)> {
    let (width, payments) = name.strip_prefix("push")?.split_once("-pay-")?;
    Some((width.parse().unwrap(), payments.parse().unwrap()))
}

// GAS observes the reserve plus the cost of GT, the jump target and
// JUMPI on the last iteration. All these loops burn over 1,000 gas
// per iteration, so a single threshold works for every trip count.
fn finish_loop(code: &mut Vec<u8>, target: u8) {
    code.push(0x61);
    code.extend(u16::try_from(GAS_RESERVE + 1000).unwrap().to_be_bytes());
    code.extend([0x5a, 0x11]); // GAS GT
    if target == 0 {
        code.push(0x5f);
    } else {
        code.extend([0x60, target]);
    }
    code.extend([0x57, 0]); // JUMPI STOP
}

// Changing the first call's gas limit leaves the contract image unchanged.
// Each iteration burns 3,500 gas, so removing six funds a plain payment.
fn push_loop(width: usize, payments: usize) -> Work {
    assert!(payments < 570);
    let repeats = 6 * (570 - payments);
    let body = Body::Push(width);
    let (cost, _) = body.cost();
    let pairs = 3460 / cost as usize;
    assert_eq!(pairs * cost as usize, 3460);
    let mut code = vec![0x5b]; // JUMPDEST
    for j in 0..pairs {
        body.append(&mut code, j);
    }
    // JUMPDEST, three PUSH1 + POP, one PUSH0 + POP and the branch cost
    // 40 gas together.
    for _ in 0..3 {
        code.extend([0x60, 1, 0x50]);
    }
    code.extend([0x5f, 0x50]);
    finish_loop(&mut code, 0);
    Work {
        code,
        used: 21_000 + 3500 * repeats as u64,
        repeats,
        events: pairs * repeats,
        selected: 0,
    }
}

const DENSE_MUL: &[&str] = &["mul-dense", "add-dense", "pop-dense", "mul-zero"];

fn dense_mul(name: &str) -> Work {
    // DUP2 supplies a constant factor while leaving the accumulator on top.
    // Both seeds are odd, so multiplication modulo 2^256 never reaches zero.
    let (operand, operation, gas, pairs) = match name {
        "mul-dense" => (0x81, 0x02, 8, 995),
        "add-dense" => (0x81, 0x01, 6, 995),
        "pop-dense" => (0x81, 0x50, 5, 995),
        "mul-zero" => (0x5f, 0x02, 7, 1137),
        _ => unreachable!(),
    };
    let mut code = vec![];
    for byte in [0xa5, 0x5b] {
        code.push(0x7f);
        code.extend([byte; 32]);
    }
    let target = u8::try_from(code.len()).unwrap();
    code.push(0x5b);
    for _ in 0..pairs {
        code.extend([operand, operation]);
    }
    finish_loop(&mut code, target);
    let repeats = 1500;
    // Two PUSH32s once. Each iteration also pays for the destination
    // and PUSH2, GAS, GT, PUSH1, JUMPI in the branch.
    Work {
        code,
        used: 21_006 + ((gas * pairs + 22) * repeats) as u64,
        repeats,
        events: pairs * repeats,
        selected: 0,
    }
}

fn workload(name: &str, i: usize) -> (Work, Slots) {
    let mix = push_payments(name);
    let transfer = TRANSFERS.contains(&name);
    let case = if let (0, Some((width, payments))) = (i, mix) {
        (push_loop(width, payments), Slots::default())
    } else if transfer || mix.is_some() {
        (
            Work {
                code: vec![],
                used: transfer_gas(name),
                repeats: usize::from(transfer),
                events: usize::from(transfer),
                selected: 0,
            },
            Slots::default(),
        )
    } else {
        match name {
            n if DENSE_MUL.contains(&n) => (dense_mul(n), Slots::default()),
            "sload" | "sstore" => storage(name, i),
            "mstore-growth" => (growing_stores(i), Slots::default()),
            n if MEMORY_GROWTH.contains(&n) || MEMORY_STEPS.contains(&n) => {
                (growing_words(n, i), Slots::default())
            }
            "precompile-mix" | "identity-96" | "identity-96-return" => {
                (precompile_calls(name, i), Slots::default())
            }
            "call-empty" | "callcode-empty" | "delegatecall-empty" | "staticcall-empty" => {
                (empty_call(name, i), Slots::default())
            }
            _ => (loop_body(name, i), Slots::default()),
        }
    };
    assert!(case.0.code.len() <= 24_576);
    case
}

const NAMES: &[&str] = &[
    "push1-pop",
    "push2-pop",
    "jumpdest",
    "swap1",
    "jump",
    "dup2-pop",
    "jumpi",
    "add",
    "dup1-pop",
    "mstore",
    "and",
    "iszero",
    "mload",
    "sub",
    "eq",
    "push0-pop",
    "lt",
    "shl",
    "shr",
    "push4-pop",
    "calldataload-empty",
    "mul",
    "sload",
    "div",
    "keccak64",
    "sstore",
    "mstore-growth",
    "call-empty",
    "staticcall-empty",
    "delegatecall-empty",
    "gaslimit-pop",
    "callcode-empty",
    "precompile-mix",
    "dup3-pop",
    "swap2",
    "dup4-pop",
    "swap3",
    "dup5-pop",
    "gt",
    "dup6-pop",
    "calldataload",
    "push20-pop",
    "dup7-pop",
    "push32-pop",
    "swap4",
    "or",
    "dup8-pop",
    "calldatasize-pop",
    "swap5",
    "not",
    "slt",
    "dup9-pop",
    "swap6",
    "push8-pop",
    "dup10-pop",
    "returndatasize-pop",
    "mulmod",
    "gas-pop",
    "dup11-pop",
    "dup12-pop",
    "caller-pop",
    "push3-pop",
    "signextend",
    "swap7",
    "callvalue-pop",
    "push16-pop",
    "dup13-pop",
    "swap8",
    "calldatacopy",
    "exp",
    "swap9",
    "dup14-pop",
    "mod",
    "sgt",
    "xor",
    "mload-aligned",
    "mload-cross",
    "mstore-aligned",
    "mstore-cross",
    "sar",
    "address-pop",
    "gasprice-pop",
    "number-pop",
    "basefee-pop",
    "blobbasefee-pop",
    "codecopy",
    "codecopy-cross",
    "mstore8",
    "identity-96",
    "identity-96-return",
];

// The two nearby samples bracket a change in witness table width for
// this program. The other samples measure scaling within a single width.
const SHIFT_SWEEP: &[&str] = &[
    "shl-000", "shl-004", "shl-005", "shl-025", "shl-050", "shl-075", "shl-100",
];

fn population(name: &str) -> (usize, usize) {
    if let Some((_, payments)) = push_payments(name) {
        return (2, 1 + payments);
    }
    match name {
        n if DENSE_MUL.contains(&n) => (1, 1),
        label if TRANSFERS.contains(&label) => (1, (12_000_000 / transfer_gas(label)) as usize),
        "sload" => (92, TXS),
        "mstore-growth" => (TXS, 2 * TXS),
        n if MEMORY_GROWTH.contains(&n) || MEMORY_STEPS.contains(&n) => (122, 122),
        _ => (TXS, TXS),
    }
}

fn recipient_index(name: &str, i: usize, accounts: usize) -> usize {
    if push_payments(name).is_some() {
        usize::from(i != 0)
    } else {
        i % accounts
    }
}

fn emit(
    dir: &Path,
    name: &str,
    window: Option<&data_windows::Sample>,
    cases: &mut File,
    details: &mut File,
) -> io::Result<()> {
    let (key, sender) = fixture_sender();
    let mut state = Prestate::new();
    state.fund(sender);
    state.world.get_mut(&sender).unwrap().balance = U256::from(1_000_000_000u64);
    let mut txs = Vec::new();
    let mut receipts = Vec::new();
    let mut rows = Vec::new();
    let (accounts, transactions) = window.map_or_else(|| population(name), |_| (1, 1));
    let child = usize::from(window.is_some_and(data_windows::Sample::nested));
    let payload = window.map(|_| data_windows::payload());
    let data = payload
        .as_ref()
        .map_or_else(|| calldata(name), |p| p.as_slice());
    // Leave space for the EIP-150 cap when forwarding a fixed gas amount.
    let reserve = if child == 1 { 220_000 } else { GAS_RESERVE };
    let kind = if name == "transfer-legacy" { 0 } else { 2 };
    let mut extra_nodes = Vec::new();
    let recipient = |i| Address::repeat_byte(0x20 + u8::try_from(i).unwrap());
    for i in 0..accounts {
        let to = recipient(i);
        let (item, slots) = match window {
            Some(sample) => (sample.install(&mut state, recipient(1)), Slots::default()),
            None => workload(name, i),
        };
        if item.code.is_empty() {
            state.fund(to);
        } else {
            state.install(to, &item.code);
        }
        if !slots.before.is_empty() {
            let root = storage_root_unhashed(slots.before.iter().copied());
            state.world.get_mut(&to).unwrap().storage_root = root;
            let leaves = slots
                .before
                .iter()
                .map(|(k, v)| (keccak256(k), encode(*v)))
                .collect();
            extra_nodes.extend(fixtures::openings(
                leaves,
                fixtures::number(root.as_slice()),
            ));
        }
        rows.push((to, item, storage_root_unhashed(slots.after)));
    }
    let Prestate {
        world: before,
        codes,
    } = state;
    assert_eq!(
        codes.len(),
        2 + child + rows.iter().filter(|(_, w, _)| !w.code.is_empty()).count()
    );
    assert_eq!(before.len(), accounts + child + 3);
    let mut after = before.clone();
    let (mut used, mut events, mut selected, mut bytes, mut loops) =
        (0u64, 0usize, 0usize, 0usize, 0usize);

    for i in 0..transactions {
        let (to, item, root) = &rows[recipient_index(name, i, accounts)];
        let to = *to;
        after.get_mut(&to).unwrap().storage_root = *root;

        let from = after.get_mut(&sender).unwrap();
        txs.push(signed(
            &key,
            from.nonce,
            Some(to),
            data,
            kind,
            item.used + reserve,
        ));
        from.nonce += 1;
        from.balance -= U256::from(item.used * 5 + 7);
        after.entry(MINER).or_default().balance += U256::from(item.used * 3);
        after.get_mut(&to).unwrap().balance += U256::from(7);
        used += item.used;
        events += item.events;
        selected += item.selected;
        loops += item.repeats;
        bytes += item.code.len();
        receipts.push(typed(
            kind,
            &[
                encode(1u64),
                encode(used),
                encode(&[0u8; 256][..]),
                list(&[]),
            ],
        ));
    }
    if window.is_none() {
        let target = match name {
            "add-dense" => 9_000_000,
            "pop-dense" => 7_500_000,
            _ => 12_000_000,
        };
        assert!(used.abs_diff(target) <= 100_000, "{name} used {used} gas");
    } else if child == 1 {
        let hash = before[&recipient(1)].code_hash;
        bytes += codes[&fixtures::number(hash.as_slice())].len();
    }
    let parent = Header::parent(&before);
    let child = parent.child(&after, &txs, &receipts, used);
    let header = parent.encode();
    let a = keccak256(&header);
    let b = keccak256(child.encode());
    let mut codes = codes.into_values().collect::<Vec<_>>();
    codes.sort_unstable();
    let hex = |items: Vec<Vec<u8>>| {
        items
            .into_iter()
            .map(const_hex::encode_prefixed)
            .collect::<Vec<_>>()
    };
    extra_nodes.extend(nodes(&before));
    if matches!(name, "sload" | "sstore") {
        extra_nodes.sort_unstable();
        extra_nodes.dedup();
    }
    let witness = serde_json::json!({"codes":hex(codes),"headers":hex(vec![header]),"state":hex(extra_nodes)});
    File::create_new(dir.join(format!("{name}.rlp")))?.write_all(&child.block(&txs, &[]))?;
    serde_json::to_writer(
        File::create_new(dir.join(format!("{name}.json")))?,
        &witness,
    )?;
    writeln!(cases, "{name} {a:#x} {b:#x} -")?;
    writeln!(
        details,
        "{name},{transactions},{used},{bytes},{loops},{events},{selected}"
    )
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let dir = args.next().expect("expected an empty output directory");
    let mut windows = Vec::new();
    let workloads = match (args.next(), args.next()) {
        (None, None) => NAMES,
        (Some(flag), None) if flag == "--shift-sweep" => SHIFT_SWEEP,
        (Some(flag), None) if flag == "--transfers" => TRANSFERS,
        (Some(flag), None) if flag == "--push-payments" => PUSH_PAYMENTS,
        (Some(flag), None) if flag == "--dense-mul" => DENSE_MUL,
        (Some(flag), None) if flag == "--memory-growth" => MEMORY_GROWTH,
        (Some(flag), None) if flag == "--memory-steps" => MEMORY_STEPS,
        (Some(flag), None) if flag == "--data-windows" => {
            windows = data_windows::cases();
            &[]
        }
        _ => {
            return Err(io::Error::other(
                "expected OUTPUT_DIR [--shift-sweep|--transfers|--push-payments|--dense-mul|--memory-growth|--memory-steps|--data-windows]",
            ));
        }
    };
    let dir = Path::new(&dir);
    fs::create_dir_all(dir)?;
    if dir.read_dir()?.next().is_some() {
        return Err(io::Error::other("output directory is not empty"));
    }
    let mut cases = File::create_new(dir.join("cases"))?;
    let mut table = File::create_new(dir.join("blocks.csv"))?;
    writeln!(
        table,
        "case,transactions,gas,code_bytes,iterations,events,selected"
    )?;
    for name in workloads {
        emit(dir, name, None, &mut cases, &mut table)?;
    }
    for (name, sample) in windows {
        emit(dir, &name, Some(&sample), &mut cases, &mut table)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_growth_control_uses_the_expected_increment() {
        for &name in MEMORY_GROWTH.iter().chain(MEMORY_STEPS) {
            let (w, _) = workload(name, 0);
            let step = match name.rsplit_once("-step") {
                Some((_, n)) => n.parse().unwrap(),
                None => 1,
            };
            let mut words = 0;
            let mut aligned = 0;
            let (code, suffix) = w.code.as_chunks::<6>();
            for op in code {
                let bytes = match op {
                    [0x62, a, b, c, 0x51, 0x50] if name.starts_with("mload") => [0, *a, *b, *c],
                    [0x59, 0x62, a, b, c, 0x52] if name.starts_with("mstore") => [0, *a, *b, *c],
                    _ => panic!("unexpected code for {name}"),
                };
                let offset = u32::from_be_bytes(bytes) as usize;
                aligned += usize::from(offset % 32 == 0);
                let needed = (offset + 32).div_ceil(32);
                assert_eq!(needed, (words + step).max(2));
                words = needed;
            }
            assert_eq!(suffix, [0, 0x60, 0]);
            assert_eq!(words, w.events * step + usize::from(step == 1));
            assert_eq!(aligned, w.selected);
            if step > 1 {
                assert_eq!(aligned, w.events.div_ceil(2));
                assert_eq!(aligned + workload(name, 1).0.selected, w.events);
            }
            assert_eq!(
                w.used,
                (21_000 + w.events * 8 + 3 * words + words * words / 512) as u64
            );
        }
    }

    #[test]
    fn matches_trace_frequencies() {
        for (name, target) in [
            ("mload", 405_860.0_f64 / 443_265.0),
            ("mstore", 461_408.0 / 561_232.0),
            ("mstore-growth", 461_408.0 / 561_232.0),
            ("calldataload", 117_705.0 / 139_459.0),
            ("jumpi", 465_337.0 / 974_765.0),
            ("sload", 55_575.0 / 90_759.0),
            ("sstore", 24_198.0 / 25_816.0),
        ] {
            let (accounts, transactions) = population(name);
            let (mut selected, mut events) = (0, 0);
            for i in 0..transactions {
                let (w, _) = workload(name, i % accounts);
                selected += w.selected;
                events += w.events;
            }
            let rate = selected as f64 / events as f64;
            if name == "sload" {
                // Every transaction has the same whole number of warm reads.
                let expected = (target * (events / transactions) as f64).round() as usize;
                assert_eq!(selected, expected * transactions);
            } else {
                assert!((rate - target).abs() < 0.0001, "{name} rate {rate}");
            }
        }
    }

    #[test]
    fn matched_loops_change_only_the_operation() {
        for (base, other, op, alt) in [
            ("mload-aligned", "mload-cross", 0, 1),
            ("mstore-aligned", "mstore-cross", 0, 1),
            ("add", "shl", 0x01, 0x1b),
            ("add", "shr", 0x01, 0x1c),
            ("add", "sar", 0x01, 0x1d),
            ("codecopy", "codecopy-cross", 0, 4),
            ("mul", "div", 0x02, 0x04),
            ("swap1", "iszero", 0x90, 0x15),
            ("push0-pop", "gaslimit-pop", 0x5f, 0x45),
            ("push0-pop", "address-pop", 0x5f, 0x30),
            ("push0-pop", "gasprice-pop", 0x5f, 0x3a),
            ("push0-pop", "number-pop", 0x5f, 0x43),
            ("push0-pop", "basefee-pop", 0x5f, 0x48),
            ("push0-pop", "blobbasefee-pop", 0x5f, 0x4a),
        ] {
            for i in 0..TXS {
                let a = loop_body(base, i);
                let b = loop_body(other, i);
                assert_eq!(
                    (a.used, a.events, a.code.len()),
                    (b.used, b.events, b.code.len())
                );
                let mut edits = 0;
                for (x, y) in a.code.iter().zip(b.code) {
                    if *x != y {
                        assert_eq!((*x, y), (op, alt));
                        edits += 1;
                    }
                }
                assert_eq!(edits * a.repeats, a.events);
            }
        }
    }

    #[test]
    fn mstore8_cycles_through_a_word_at_the_same_cost_as_mstore() {
        let mut code = Vec::new();
        for i in 0..64 {
            code.clear();
            body("mstore8").append(&mut code, i);
            assert!(
                matches!(code.as_slice(), [0x60, _, 0x60, lane, 0x53] if usize::from(*lane) == i % 32)
            );
        }
        for tx in 0..TXS {
            let byte = loop_body("mstore8", tx);
            let word = loop_body("mstore-aligned", tx);
            assert_eq!((byte.events, byte.used), (word.events, word.used));
        }
    }

    #[test]
    fn identity_writes_back_to_the_input_only_in_the_return_case() {
        for (name, output, gas) in [
            ("identity-96", &[0x5f][..], 153),
            ("identity-96-return", &[0x60, 96][..], 154),
        ] {
            let work = precompile_calls(name, 0);
            let call = [
                output,
                &[
                    0x5f, 0x61, 0, 96, 0x5f, 0x60, 4, 0x5a, 0xfa, 0x15, 0x5f, 0x57,
                ],
            ]
            .concat();
            let payload = &work.code[3 * 37..work.code.len() - 3];
            assert_eq!(payload, call.repeat(work.events));
            assert_eq!(work.used, 21_036 + gas * work.events as u64);
        }
    }

    #[test]
    fn shift_sweep_only_replaces_adds() {
        for tx in 0..TXS {
            let mut previous = loop_body("add", tx);
            let mut count = 0;
            for name in SHIFT_SWEEP {
                let next = loop_body(name, tx);
                assert_eq!(
                    (previous.used, previous.events, previous.code.len()),
                    (next.used, next.events, next.code.len())
                );
                for (a, b) in previous.code.iter().zip(&next.code) {
                    if a != b {
                        assert_eq!((*a, *b), (1, 0x1b));
                        count += next.repeats;
                    }
                }
                assert_eq!(next.selected, count);
                previous = next;
            }
            assert_eq!(previous.selected, previous.events);
            assert_eq!(previous.code, loop_body("shl", tx).code);
        }
    }

    #[test]
    fn dense_references_replace_only_mul() {
        let mul = dense_mul("mul-dense");
        assert_eq!(mul.events, 1_492_500);
        for (name, op, gap) in [("add-dense", 1, 2), ("pop-dense", 0x50, 3)] {
            let other = dense_mul(name);
            assert_eq!(other.events, mul.events);
            assert_eq!(other.code.len(), mul.code.len());
            assert_eq!(mul.used - other.used, gap * mul.events as u64);
            let mut edits = 0;
            for (&a, &b) in mul.code.iter().zip(&other.code) {
                if a != b {
                    assert_eq!((a, b), (0x02, op));
                    edits += 1;
                }
            }
            assert_eq!(edits * other.repeats, other.events);
        }
        let zero = dense_mul("mul-zero");
        assert_eq!(zero.events, 1_705_500);
        assert_eq!(mul.used - zero.used, 1500);
    }

    #[test]
    fn each_payment_replaces_six_identical_iterations() {
        let mut names = std::collections::BTreeSet::new();
        for &name in PUSH_PAYMENTS {
            assert!(names.insert(name));
            if name == "transfer-type2" {
                continue;
            }
            let (width, payments) = push_payments(name).unwrap();
            let (accounts, transactions) = population(name);
            let (call, _) = workload(name, 0);
            let (payment, _) = workload(name, 1);
            assert_eq!(transactions, 1 + payments);
            assert_eq!(call.code, push_loop(width, 0).code);
            assert_eq!(call.repeats + 6 * payments, 3420);
            assert_eq!(call.used + payment.used * payments as u64, 11_991_000);
            assert!(payment.code.is_empty());
            assert_eq!((payment.used, payment.events), (21_000, 0));
            for i in 0..transactions {
                assert_eq!(recipient_index(name, i, accounts), usize::from(i > 0));
            }
        }
    }

    #[test]
    fn all_cases_fit_the_gas_window() {
        let mut names = std::collections::BTreeSet::new();
        for &name in NAMES
            .iter()
            .chain(SHIFT_SWEEP)
            .chain(TRANSFERS)
            .chain(MEMORY_GROWTH)
            .chain(MEMORY_STEPS)
        {
            assert!(names.insert(name));
            let (accounts, transactions) = population(name);
            let mut gas = 0;
            for i in 0..transactions {
                let (w, _) = workload(name, i % accounts);
                assert!(w.selected <= w.events && w.events > 0);
                gas += w.used;
            }
            assert!(gas.abs_diff(12_000_000) <= 100_000, "{name} used {gas} gas");
        }
    }
}
