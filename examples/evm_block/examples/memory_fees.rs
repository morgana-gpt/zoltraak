//! Attribute live Boolean cells to memory fees and their square products.
//! Square counts include both products used for the short path's remainder.
//! Shifts, selects and additions used for the increment count as fee work.
//!
//! Run memory_fees [--all STATS.json] WORKERS BLOCK.rlp WITNESS.json [BLOCK.rlp WITNESS.json ...]
//! on previously verified inputs. This diagnostic only generates witnesses.
//! Case numbers start at zero in argument order. Each row describes a physical
//! component that evaluates a memory fee. Use --all with the same program's
//! prove_cost capture to include no-growth paths and count the whole program
//! without trailing padding. Multiply each live row count by calls for cells.
use evm_block::{Input, decode_witness, execute};
use rcs::dsl::build::{Bag, Program, Scope};
use serde::Deserialize;
use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Other,
    Fee,
    Square,
}

fn owners(scopes: &[Scope]) -> Vec<Owner> {
    let mut path = vec![Owner::Other];
    for s in scopes {
        assert_eq!(path.len(), s.id);
        let owner = match (path[s.parent], s.helper) {
            (_, "evm::memory::memory_cost" | "evm::memory::word_growth_cost") => Owner::Fee,
            (Owner::Fee, "rcs::dsl::build::helpers::multiply::mul") => Owner::Square,
            (parent, _) => parent,
        };
        path.push(owner);
    }
    path
}

// The allocator can split a single scope into discontiguous physical ranges.
// Visit every leaf in placement order, including any subword padding.
fn assign(bags: &[Bag], path: &[Owner], parent: usize, out: &mut Vec<Owner>) {
    for bag in bags {
        match bag {
            Bag::Leaf { bits, .. } => out.extend(std::iter::repeat_n(path[parent], *bits)),
            Bag::Group { id, children, .. } => assign(children, path, *id, out),
        }
    }
}

fn squares(bits: &[Owner]) -> usize {
    bits.iter().filter(|&&x| x == Owner::Square).count()
}

struct Layout {
    component: usize,
    witness_bits: usize,
    square_witness_bits: usize,
    targets: Vec<Owner>,
}

#[derive(Deserialize)]
struct Stats {
    components: Vec<Widths>,
}

#[derive(Deserialize)]
struct Widths {
    boolean_targets: usize,
    witness_bits: usize,
}

fn layouts(stats: Option<&Stats>) -> Vec<Layout> {
    let program = program::Target::build();
    if let Some(stats) = stats {
        assert_eq!(stats.components.len(), program.components.len());
    }
    let mut selected = Vec::new();
    for (component, c) in program.components.iter().enumerate() {
        let path = owners(c.scopes());
        if stats.is_none() && !path.contains(&Owner::Fee) {
            continue;
        }
        let mut witness = Vec::new();
        let mut targets = Vec::new();
        assign(c.witness.bags(), &path, 0, &mut witness);
        assign(c.boolean.layout.bags(), &path, 0, &mut targets);
        assert_eq!(witness.len(), c.witness.bits);
        assert_eq!(targets.len(), c.boolean.layout.bits);
        // A final subword can occupy a wider slot. Keep internal holes but
        // use the key's prefix for the tail and its sizes for custom ports.
        let mut witness_bits = witness.len();
        if let Some(stats) = stats {
            let widths = &stats.components[component];
            assert!(widths.boolean_targets <= targets.len());
            assert_eq!(
                widths.boolean_targets.div_ceil(64),
                targets.len().div_ceil(64)
            );
            targets.truncate(widths.boolean_targets);
            witness_bits = widths.witness_bits;
            witness.truncate(witness_bits);
        }
        selected.push(Layout {
            component,
            witness_bits,
            square_witness_bits: squares(&witness),
            targets,
        });
    }
    selected
}

#[derive(Default)]
struct Live {
    rows: usize,
    squares: usize,
    fees: usize,
    exclusive: usize,
    shared: usize,
    indices: Vec<usize>,
}

fn count(targets: &[Owner], calls: usize, operands: [&[u64]; 3]) -> Live {
    let width = targets.len().div_ceil(64);
    assert!(operands.iter().all(|v| v.len() == calls * width));
    let mut live = Live::default();
    for (group, slice) in targets.chunks(64).enumerate() {
        // The prover retains a group if any operand is nonzero on any call.
        if !(0..calls).any(|i| operands.iter().any(|v| v[i * width + group] != 0)) {
            continue;
        }
        let n = squares(slice);
        live.indices.push(group);
        live.rows += slice.len();
        live.squares += n;
        live.fees += slice.iter().filter(|&&x| x != Owner::Other).count();
        live.exclusive += usize::from(n == slice.len());
        live.shared += usize::from(n != 0 && n != slice.len());
    }
    live
}

fn main() -> Result<(), Box<dyn Error>> {
    let usage =
        "expected [--all STATS.json] WORKERS BLOCK.rlp WITNESS.json [BLOCK.rlp WITNESS.json ...]";
    let mut args = env::args_os().skip(1).peekable();
    let stats = if args.next_if(|s| s == "--all").is_some() {
        Some(serde_json::from_slice(&fs::read(
            args.next().ok_or(usage)?,
        )?)?)
    } else {
        None
    };
    let workers = args.next().ok_or(usage)?.to_str().ok_or(usage)?.parse()?;
    if workers == 0 || args.len() == 0 || !args.len().is_multiple_of(2) {
        return Err(usage.into());
    }
    let selected = layouts(stats.as_ref());
    if !selected.iter().any(|x| squares(&x.targets) != 0) {
        return Err("memory square scopes not found in this program".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "case,component,calls,raw_targets,raw_square_targets,witness_bits,square_witness_bits,\
         live_rows,live_square_rows,live_fee_rows,live_groups,live_square_only_groups,\
         live_square_shared_groups,live_group_indices"
    )?;
    for case in 0..args.len() / 2 {
        let block = fs::read(args.next().ok_or(usage)?)?;
        let witness = decode_witness(&fs::read(args.next().ok_or(usage)?)?)?;
        let generated = execute(Input::from_rlp(&block, witness)?, workers)?;
        for l in &selected {
            let c = &generated.components[l.component];
            assert_eq!(c.stride.boolean, l.targets.len().div_ceil(64));
            let start = c.base.boolean;
            let end = start + c.count * c.stride.boolean;
            let columns = generated.images.boolean.each_ref().map(|v| &v[start..end]);
            let live = count(&l.targets, c.count, columns);
            let indices = live
                .indices
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>();
            writeln!(
                out,
                "{case},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                l.component,
                c.count,
                l.targets.len(),
                squares(&l.targets),
                l.witness_bits,
                l.square_witness_bits,
                live.rows,
                live.squares,
                live.fees,
                indices.len(),
                live.exclusive,
                live.shared,
                indices.join(" ")
            )?;
        }
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_multiplication_inside_a_memory_fee_counts_as_a_square() {
        let mul = "rcs::dsl::build::helpers::multiply::mul";
        let helper = |id, parent, helper| Scope { id, parent, helper };
        let path = owners(&[
            helper(1, 0, mul),
            helper(2, 0, "evm::memory::memory_cost"),
            helper(3, 2, mul),
            helper(4, 3, "nested"),
            helper(5, 2, "addition"),
            helper(6, 0, "evm::memory::word_growth_cost"),
            helper(7, 6, mul),
            helper(8, 6, "select"),
        ]);
        assert!(path[1] == Owner::Other);
        assert!(path[2] == Owner::Fee);
        assert!(path[3] == Owner::Square && path[4] == Owner::Square);
        assert!(path[5] == Owner::Fee);
        assert!(path[6] == Owner::Fee && path[7] == Owner::Square && path[8] == Owner::Fee);
    }

    #[test]
    fn shared_groups_and_short_tail_use_the_union_over_calls() {
        let mut tags = [Owner::Square; 197];
        tags[0] = Owner::Fee;
        tags[1] = Owner::Other;
        let a = [0, 0, 3, 0, 0, 0, 0, 0];
        let b = [0, 0, 0, 0, 0, 0, 0, 1];
        let c = [0, 0, 0, 0, 7, 0, 0, 0];
        let z = count(&tags, 2, [&a, &b, &c]);
        assert_eq!(z.indices, [0, 2, 3]);
        assert_eq!((z.rows, z.fees, z.squares), (133, 132, 131));
        assert_eq!((z.exclusive, z.shared), (2, 1));
        assert_eq!(count(&tags, 0, [&[]; 3]).rows, 0);
    }
}
