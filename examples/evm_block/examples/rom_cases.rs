//! Generate nine independent Osaka block fixtures for decoded instruction benchmarks.
//!
//! From examples/evm_block after witness code generation, run
//! `cargo run --release --example rom_cases -- OUTPUT_DIR`. Use a new or empty directory.
//! The `cases` file contains a stem, parent hash, child hash and a dash per line.
//! For prove_cost pass the two hashes, STEM.rlp, STEM.json and the dash for each case.
//!
//! coverage.csv describes only signed calls. Eager starts include all valid instruction
//! boundaries, active starts count distinct fetched PCs per image, and folded counts
//! omit only arrivals at JUMPDEST by taken branches. An implicit STOP outside the image
//! counts as a fetch without a published instruction. These are predicted counts.
//! The fault block includes attempted PUSHes in the fetch counts. Its
//! failing PUSHes create no ROM rows. Run prove_cost to check execution
//! against the generated headers, including the failed receipts.
#[path = "../fixtures.rs"]
mod fixtures;

use alloy_primitives::{Address, U256, keccak256};
use alloy_rlp::encode;
use fixtures::{Header, MINER, Prestate, fixture_sender, list, nodes, signed, typed};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

struct Image {
    code: Vec<u8>,
    gas: u64,
    calls: usize,
    failed: bool,
}

#[derive(Default)]
struct Coverage {
    bytes: usize,
    starts: usize,
    active: usize,
    folded_active: usize,
    fetches: usize,
    taken: usize,
    outside: usize,
    pushes: usize,
    crossing: usize,
    truncated: usize,
    jumpdest_bits: usize,
    data_5b: usize,
    lanes: [u32; 32],
}

impl Coverage {
    // The constructors specify the visit counts analytically. Count instruction
    // boundaries independently, including unreachable bytes and truncated pushes.
    // "jumped" counts arrivals by a taken branch, excluding sequential entry.
    fn add(
        &mut self,
        code: Vec<u8>,
        calls: usize,
        gas: u64,
        outside: bool,
        visits: impl Fn(usize) -> (usize, usize),
    ) -> Image {
        let image = self.count(code, calls, outside, visits);
        assert_eq!(image.gas, 21_000 + gas);
        image
    }

    fn fault(
        &mut self,
        code: Vec<u8>,
        calls: usize,
        allowance: u64,
        visits: impl Fn(usize) -> (usize, usize),
    ) -> Image {
        let mut image = self.count(code, calls, false, visits);
        image.gas = 21_000 + allowance;
        image.failed = true;
        image
    }

    fn count(
        &mut self,
        code: Vec<u8>,
        calls: usize,
        outside: bool,
        visits: impl Fn(usize) -> (usize, usize),
    ) -> Image {
        assert!(!code.is_empty() && code.len() <= 24_576 && calls > 0);
        let mut charge = 0u64;
        let mut pc = 0;
        self.bytes += code.len();
        while pc < code.len() {
            let op = code[pc];
            let width = if (0x60..=0x7f).contains(&op) {
                usize::from(op - 0x5f)
            } else {
                0
            };
            let next = pc + 1 + width;
            let (hits, jumped) = visits(pc);
            assert!(jumped <= hits && (jumped == 0 || op == 0x5b));
            self.starts += 1;
            self.active += usize::from(hits > 0);
            self.folded_active += usize::from(hits > jumped);
            self.jumpdest_bits += usize::from(op == 0x5b);
            self.data_5b += code[pc + 1..next.min(code.len())]
                .iter()
                .filter(|&&v| v == 0x5b)
                .count();
            self.fetches += hits * calls;
            self.taken += jumped * calls;
            if width > 0 {
                self.pushes += hits * calls;
                self.crossing += usize::from((pc + 1) / 32 != (next - 1) / 32) * hits * calls;
                self.truncated += usize::from(next > code.len()) * hits * calls;
                if hits > 0 {
                    self.lanes[width - 1] |= 1 << ((pc + 1) % 32);
                }
            }
            if hits != 0 {
                let price = match op {
                    0 => 0,
                    0x5b => 1,
                    0x50 | 0x58 => 2,
                    0x03 | 0x18 | 0x60..=0x7f | 0x80 | 0x90 => 3,
                    0x56 => 8,
                    0x57 => 10,
                    _ => panic!("unexpected executed instruction at {pc}"),
                };
                charge += hits as u64 * price;
            }
            pc = next;
        }
        if outside {
            self.outside += calls;
            self.fetches += calls;
        }
        assert!(21_000 + charge <= 100_000);
        Image {
            code,
            calls,
            gas: 21_000 + charge,
            failed: false,
        }
    }
}

fn cold(s: &mut Coverage, cold_stop: bool) -> Vec<Image> {
    (0..16u8)
        .map(|tag| {
            // All images have the maximum runtime length. The distinct PUSH1
            // payload prevents the resolver sharing the same image across calls.
            let mut code = vec![0x60, 0x50 + tag, 0x50];
            code.extend([0x58, 0x50].repeat(12_286)); // PC, POP
            code.push(0);
            assert_eq!(code.len(), 24_576);
            if cold_stop {
                code[3] = 0;
            }
            let gas = if cold_stop { 5 } else { 5 + 4 * 12_286 };
            s.add(code, 1, gas, false, |pc| {
                (usize::from(!cold_stop || pc <= 3), 0)
            })
        })
        .collect()
}

fn mixed_once(s: &mut Coverage) -> Vec<Image> {
    let images = (0..16u8)
        .map(|tag| {
            let mut code = vec![0x60, 0x50 + tag, 0x50];
            for i in 0usize..1280 {
                let width = i % 32 + 1;
                code.push(0x5f + width as u8);
                code.push(0x5b); // payload, never a valid JUMPDEST
                code.extend((1..width).map(|j| (17 * i + 149 * j + 11) as u8));
                code.push(0x50);
                // Advance 593 bytes per cycle, covering all offsets for every width.
                if width == 32 {
                    code.push(0x5b);
                }
            }
            code.push(0);
            assert_eq!(code.len(), 23_724);
            s.add(code, 1, 5 * 1281 + 40, false, |_| (1, 0))
        })
        .collect();
    assert_eq!(s.lanes, [u32::MAX; 32]);
    images
}

// A short branch to the final byte of a 32-byte word. Destination checks
// must also distinguish the embedded 0x5b in the skipped PUSH1 below.
fn branch(code: &mut Vec<u8>, conditional: bool) -> (usize, u8) {
    if conditional {
        code.extend([0x60, 1]);
    }
    code.extend([0x60, 31, if conditional { 0x57 } else { 0x56 }]);
    let gap = code.len();
    code.extend([0xfe, 0x60, 0x5b]);
    code.resize(31, 0);
    code.push(0x5b);
    (gap, u8::try_from(gap + 2).unwrap())
}

fn repeated(s: &mut Coverage, conditional: bool) -> Vec<Image> {
    const N: usize = 1024;
    let mut code = vec![0x61]; // PUSH2 counter
    code.extend((N as u16).to_be_bytes());
    code.push(0x5b); // loop entry at 3, also entered by fallthrough on the first iteration
    let (gap, data) = branch(&mut code, conditional);
    assert_eq!(code.len(), 32);
    // PC must read 32. A mismatch takes the branch to a non-instruction.
    // The normal JUMPI skips that invalid target without consulting its mask.
    code.extend([0x58, 0x60, 32, 0x18, 0x60, data, 0x57]);
    // Subtract 1 from the counter. Jump to PC 3 while it remains nonzero.
    code.extend([0x60, 1, 0x90, 0x03, 0x80, 0x60, 3, 0x57]);
    let done = code.len();
    code.extend([0x50, 0]);
    let gas = 5 + N as u64 * if conditional { 64 } else { 59 };
    vec![s.add(code, 16, gas, false, |pc| {
        if pc == 0 || pc >= done {
            return (1, 0);
        }
        if (gap..31).contains(&pc) {
            return (0, 0);
        }
        let jumped = match pc {
            3 => N - 1,
            31 => N,
            _ => 0,
        };
        (N, jumped)
    })]
}

fn last_byte(s: &mut Coverage) -> Vec<Image> {
    [false, true]
        .map(|conditional| {
            let mut code = Vec::new();
            let (gap, _) = branch(&mut code, conditional);
            assert_eq!(code.len(), 32);
            s.add(code, 1, if conditional { 17 } else { 12 }, true, |pc| {
                (usize::from(pc < gap || pc == 31), usize::from(pc == 31))
            })
        })
        .into()
}

fn truncated(s: &mut Coverage) -> Vec<Image> {
    (1..=32usize)
        .map(|width| {
            let prefix = 30 + width % 2;
            let mut code = vec![0x5b; prefix];
            code.push(0x5f + width as u8);
            // Missing last byte, including PUSH1 with no payload. The next fetch
            // is at prefix + 1 + width, one byte beyond the physical end.
            code.extend(std::iter::repeat_n(0x5b, width - 1));
            s.add(code, 1, prefix as u64 + 3, true, |_| (1, 0))
        })
        .collect()
}

// Revisit every PUSH width in one transaction and across transactions.
// With the mixed fixture this also covers both timestamp comparisons for
// every width without relying on the distribution of opcodes in a block.
fn every_width(s: &mut Coverage) -> Vec<Image> {
    let mut code = vec![0x60, 2, 0x5b]; // Two passes from PC 2.
    for n in 1..=32 {
        code.push(0x5f + n);
        code.extend(std::iter::repeat_n(0x5b, usize::from(n)));
        code.push(0x50);
    }
    code.extend([0x60, 1, 0x90, 0x03, 0x80, 0x60, 2, 0x57]);
    let done = code.len();
    code.extend([0x50, 0]);
    let gas = 3 + 2 * (1 + 32 * 5 + 25) + 2;
    vec![s.add(code, 2, gas, false, |pc| {
        if pc == 0 || pc >= done {
            (1, 0)
        } else {
            (2, usize::from(pc == 2))
        }
    })]
}

// Exceptional halts consume the entire gas limit and undo the call value.
// Specify the expected executed prefix, independently of the EVM runner.
fn faults(s: &mut Coverage) -> Vec<Image> {
    let mut images = Vec::new();
    let once = |_| (1, 0);
    images.push(s.fault([0x60, 0x5b].repeat(1025), 1, 10_000, once)); // stack full
    images.push(s.fault(vec![0x60, 0], 1, 2, once)); // PUSH costs 3

    for jump in [0x56, 0x57] {
        images.push(s.fault(vec![jump], 1, 64, once)); // no operands
        let (prefix, cost) = if jump == 0x57 {
            (vec![0x60, 1], 3 + 3 + 10) // true condition
        } else {
            (vec![], 3 + 8)
        };
        let dst = prefix.len() + 3;
        let branch =
            |target, tail: &[u8]| [prefix.as_slice(), &[0x60, target, jump], tail].concat();
        let before_dst = |pc| (usize::from(pc < dst), 0);
        images.push(s.fault(branch(dst as u8, &[0x5b, 0]), 1, cost - 1, before_dst));

        // Jump to an ordinary opcode, past EOF, or into a PUSH1 payload
        // which has the right byte but is not an instruction.
        for target in [0, u8::MAX, dst as u8 + 1] {
            images.push(s.fault(branch(target, &[0x60, 0x5b]), 1, 64, before_dst));
        }
        // A valid low 32-bit PC with bit 32 set is also invalid.
        let wide_dst = dst + 4;
        let code = [
            prefix.as_slice(),
            &[0x64, 1, 0, 0, 0, wide_dst as u8, jump, 0x5b],
        ]
        .concat();
        images.push(s.fault(code, 1, 64, |pc| (usize::from(pc < wide_dst), 0)));

        // Spend exactly the remaining gas on the jump. The target needs
        // one more gas. Calling twice exercises cold and cross-tx reads.
        images.push(s.fault(branch(dst as u8, &[0x5b]), 2, cost, |pc| {
            (1, usize::from(pc == dst))
        }));

        // Enter PC 0 sequentially, then reach it again with zero gas in
        // the same transaction. Only the second arrival uses a jump.
        let code = [&[0x5b][..], &branch(0, &[])].concat();
        images.push(s.fault(
            code,
            1,
            1 + cost,
            |pc| {
                if pc == 0 { (2, 1) } else { (1, 0) }
            },
        ));
    }
    images
}

fn emit(
    dir: &Path,
    name: &str,
    images: &[Image],
    s: &Coverage,
    cases: &mut File,
    table: &mut File,
) -> io::Result<()> {
    let (key, sender) = fixture_sender();
    let recipient = |i: usize| Address::repeat_byte(0x40 + u8::try_from(i).unwrap());
    let mut state = Prestate::new();
    for (i, image) in images.iter().enumerate() {
        state.install(recipient(i), &image.code);
    }
    state.fund(sender);
    let Prestate {
        world: before,
        codes,
    } = state;
    assert_eq!(codes.len(), images.len() + 2, "duplicate code image");
    let mut after = before.clone();
    let mut transactions = Vec::new();
    let mut receipts = Vec::new();
    let mut used = 0u64;
    for (i, image) in images.iter().enumerate() {
        let to = recipient(i);
        for _ in 0..image.calls {
            let from = after.get_mut(&sender).unwrap();
            assert!(from.balance >= U256::from(2_500_007u64));
            let limit = if image.failed { image.gas } else { 100_000 };
            let value = if image.failed { 0 } else { 7 };
            transactions.push(signed(&key, from.nonce, Some(to), &[], 2, limit));
            used += image.gas;
            from.nonce += 1;
            from.balance -= U256::from(5 * image.gas + value);
            after.entry(MINER).or_default().balance += U256::from(3 * image.gas);
            after.get_mut(&to).unwrap().balance += U256::from(value);
            receipts.push(typed(
                2,
                &[
                    encode(u64::from(!image.failed)),
                    encode(used),
                    encode(&[0u8; 256][..]),
                    list(&[]),
                ],
            ));
        }
    }

    let parent = Header::parent(&before);
    let header = parent.encode();
    let parent_hash = keccak256(&header);
    let child = parent.child(&after, &transactions, &receipts, used);
    let child_hash = keccak256(child.encode());
    let raw = child.block(&transactions, &[]);
    let mut codes = codes.into_values().collect::<Vec<_>>();
    codes.sort_unstable();
    let hex = |items: Vec<Vec<u8>>| {
        items
            .into_iter()
            .map(const_hex::encode_prefixed)
            .collect::<Vec<_>>()
    };
    let witness = serde_json::json!({
        "codes": hex(codes),
        "headers": hex(vec![header]),
        "state": hex(nodes(&before)),
    });
    File::create_new(dir.join(format!("{name}.rlp")))?.write_all(&raw)?;
    serde_json::to_writer(
        File::create_new(dir.join(format!("{name}.json")))?,
        &witness,
    )?;
    writeln!(cases, "{name} {parent_hash:#x} {child_hash:#x} -")?;
    let fields = [
        transactions.len(),
        used as usize,
        images.len(),
        s.bytes,
        s.starts,
        s.active,
        s.folded_active,
        s.fetches,
        s.fetches - s.taken,
        s.taken,
        s.outside,
        s.pushes,
        s.crossing,
        s.truncated,
        s.jumpdest_bits,
        s.data_5b,
        s.lanes.iter().map(|v| v.count_ones() as usize).sum(),
    ];
    write!(table, "{name}")?;
    for value in fields {
        write!(table, ",{value}")?;
    }
    writeln!(table)
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    if args.len() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: rom_cases OUTPUT_DIR",
        ));
    }
    let dir = args.next().unwrap();
    let dir = Path::new(&dir);
    fs::create_dir_all(dir)?;
    if fs::read_dir(dir)?.next().transpose()?.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::DirectoryNotEmpty,
            "expected an empty output directory",
        ));
    }
    let mut cases = File::create_new(dir.join("cases"))?;
    let mut table = File::create_new(dir.join("coverage.csv"))?;
    table.write_all(
        concat!(
            "case,txs,gas,images,bytes,eager_starts,active_starts,folded_active_starts,",
            "fetches,folded_fetches,taken_jumps,out_of_range_stop_fetches,push_reads,",
            "crossing_immediates,truncated_pushes,jumpdest_bits,payload_5b,width_offset_pairs\n"
        )
        .as_bytes(),
    )?;
    type Case = (&'static str, fn(&mut Coverage) -> Vec<Image>);
    const CASES: [Case; 9] = [
        ("rom-cold-full", |s| cold(s, false)),
        ("rom-cold-stop", |s| cold(s, true)),
        ("rom-mixed-once", mixed_once),
        ("rom-jump", |s| repeated(s, false)),
        ("rom-jumpi", |s| repeated(s, true)),
        ("rom-last", last_byte),
        ("rom-truncated", truncated),
        ("rom-every-width", every_width),
        ("rom-faults", faults),
    ];
    for (name, make) in CASES {
        let mut coverage = Coverage::default();
        let images = make(&mut coverage);
        emit(dir, name, &images, &coverage, &mut cases, &mut table)?;
    }
    Ok(())
}
