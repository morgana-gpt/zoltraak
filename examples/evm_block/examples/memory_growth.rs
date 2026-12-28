//! Count successful MLOAD/MSTORE calls by old and new memory extents.
//! Run memory_growth WORKERS BLOCK.rlp WITNESS.json [BLOCK.rlp WITNESS.json ...]
//! on previously verified inputs. Case numbers start at zero in argument order.
//! This diagnostic generates witnesses and checks each debit against the
//! ordinary gas schedule. It does not generate or verify proofs.
use evm::{Evm, HOT_WIDTHS};
use evm_block::{Input, decode_witness, execute};
use rcs::dsl::build::Program;
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs,
    io::{self, Write},
    num::NonZeroUsize,
};

// A scratch tuple carries a tag, transaction, address and last clock before
// the 256-bit value. A hot transfer begins with a call tag and target ID.
const VALUE: usize = 8 + 24 + 32 + 40;
const SCRATCH: usize = VALUE + 256;
const COUNTERS: usize = 8 + 64 + HOT_WIDTHS[0] + HOT_WIDTHS[1];
const WORDS: usize = 32 + 11; // gas, stack height

fn access_paths() -> Vec<usize> {
    let program = program::Target::build();
    assert_eq!(program.components.len(), writer::C);
    let mut paths = Vec::new();
    for opcode in [0x51, 0x52] {
        let entry = writer::component_index(opcode);
        for &id in program.paths(entry) {
            let [left, right] = writer::TUPLE_BITS[id];
            // Faults touch at most the two popped operands before exiting.
            if right.len() < 4 {
                continue;
            }
            let (&hot, scratch) = right.split_last().unwrap();
            assert_eq!(left, right);
            assert_eq!(hot, 8 + 64 + HOT_WIDTHS.iter().sum::<usize>());
            assert!(matches!(scratch.len(), 3 | 4));
            assert!(scratch.iter().all(|&bits| bits == SCRATCH));
            paths.push(id);
        }
    }
    paths.sort_unstable();
    paths.dedup();
    paths
}

fn read64(words: &[u64], bit: usize) -> u64 {
    let i = bit / 64;
    let j = bit % 64;
    if j == 0 {
        words[i]
    } else {
        (words[i] >> j) | (words[i + 1] << (64 - j))
    }
}

fn price(w: u64) -> u64 {
    3 * w + w * w / 512
}

fn main() -> Result<(), Box<dyn Error>> {
    let usage = "expected WORKERS BLOCK.rlp WITNESS.json [BLOCK.rlp WITNESS.json ...]";
    let mut args = env::args_os().skip(1);
    let workers = args
        .next()
        .ok_or(usage)?
        .to_str()
        .ok_or(usage)?
        .parse::<NonZeroUsize>()?
        .get();
    if args.len() == 0 || !args.len().is_multiple_of(2) {
        return Err(usage.into());
    }
    let paths = access_paths();
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "case,component,opcode,aligned,old_words,new_words,added_words,calls"
    )?;
    for case in 0..args.len() / 2 {
        let block = fs::read(args.next().unwrap())?;
        let pre = decode_witness(&fs::read(args.next().unwrap())?)?;
        let data = execute(Input::from_rlp(&block, pre)?, workers)?;
        for &id in &paths {
            let c = &data.components[id];
            if c.count == 0 {
                continue;
            }
            let scratch = writer::TUPLE_BITS[id][1].len() - 1;
            let start = scratch * SCRATCH;
            let row = |side: usize, i: usize| {
                let stride = c.stride.permutation[side];
                let at = c.base.permutation[side] + i * stride;
                &data.images.permutation[side][at..at + stride]
            };
            let mut groups = BTreeMap::new();
            for i in 0..c.count {
                let r = row(1, i);
                assert_eq!(read64(r, start) as u8, Evm::CALL_TAG);
                let opcode = read64(r, start + 8);
                if opcode == 0x53 {
                    // MSTORE8 shares the store entry.
                    continue;
                }
                assert!(matches!(opcode, 0x51 | 0x52));
                let l = row(0, i);
                assert_eq!(read64(l, start) as u8, Evm::CALL_TAG);
                let before = read64(r, start + COUNTERS);
                let after = read64(l, start + COUNTERS);
                let (w, n) = (before >> WORDS, after >> WORDS);
                // The first stack pop supplies the offset on both opcodes.
                let offset = read64(r, VALUE);
                for limb in 1..4 {
                    assert_eq!(read64(r, VALUE + limb * 64), 0);
                }
                assert!(offset < 1 << 26);
                assert_eq!(n, w.max((offset + 32).div_ceil(32)));
                let aligned = offset.is_multiple_of(32);
                assert_eq!(scratch, if aligned { 3 } else { 4 });
                assert_eq!(
                    before as u32 as u64,
                    after as u32 as u64 + 3 + price(n) - price(w)
                );
                *groups.entry((opcode, aligned, w, n)).or_insert(0usize) += 1;
            }
            for ((opcode, aligned, w, n), count) in groups {
                writeln!(
                    out,
                    "{case},{id},{opcode},{},{w},{n},{},{count}",
                    u8::from(aligned),
                    n - w
                )?;
            }
        }
    }
    out.flush()?;
    Ok(())
}

#[test]
fn packed_reads_at_word_boundaries_and_across_limbs() {
    let words = [0x0123456789abcdef, 0xfedcba9876543210];
    assert_eq!(read64(&words, 0), words[0]);
    assert_eq!(read64(&words, 64), words[1]);
    assert_eq!(read64(&words, 8), 0x100123456789abcd);
    assert_eq!(read64(&words, 40), 0x9876543210012345);
}
