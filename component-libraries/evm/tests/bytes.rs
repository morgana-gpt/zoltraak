//! Exercise every backing word count for small vectors, including failed accesses.
mod common;

use common::Fixture;
use evm::{Context, HOT_WIDTHS, Stack};
use rcs::dsl::build::*;

#[component(wtns_inputs = HOT_WIDTHS)]
fn load(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let zero = ctx.b.constant(256, &[0; 4]);
    let words = ctx.try_mload_words::<4>(offset).unwrap_or([zero; 4]);
    b.wtns_return(words);
}

#[component(wtns_inputs = HOT_WIDTHS)]
fn scalar_load(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let addresses = addresses(&mut ctx, offset);
    let words = addresses.map(|addr| ctx.try_mload(addr).unwrap());
    b.wtns_return(words);
}

#[component(wtns_inputs = HOT_WIDTHS)]
fn rom(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let image = ctx.hot().code_id();
    let length = ctx.b.constant(32, &[160]);
    let words = ctx.rom_view(image, length).load_words_padded::<4>(offset);
    b.wtns_return(words);
}

#[component(wtns_inputs = HOT_WIDTHS)]
fn raw(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let bytes = ctx.calldata().read_bytes(offset, 17);
    assert_eq!(bytes.bits(), 136);
    b.wtns_return([bytes]);
}

#[component(wtns_inputs = HOT_WIDTHS)]
fn store(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    let _ok = ctx.try_mstore_words(offset, [offset; 4]);
    b.wtns_return([]);
}

#[component(wtns_inputs = HOT_WIDTHS)]
fn scalar_store(b: &mut Builder<Fixture>) {
    let mut ctx = Context::receive(b);
    let offset = ctx.pop();
    for addr in addresses(&mut ctx, offset) {
        assert!(ctx.try_mstore(addr, offset));
    }
    b.wtns_return([]);
}

fn addresses(ctx: &mut Context<Fixture>, offset: AffineUN) -> [AffineUN; 4] {
    let stride = ctx.b.constant(256, &[32, 0, 0, 0]);
    let mut addresses = [offset; 4];
    for i in 1..4 {
        addresses[i] = helpers::checked_add(ctx.b, addresses[i - 1], stride);
    }
    addresses
}

component_registry!(ACCESS: [load, scalar_load, store, scalar_store, rom, raw]);

fn preview(id: &'static str, path: &[bool]) -> BuiltComponent {
    ACCESS.target(id).preview(&Fixture, path).unwrap()
}

fn boolean_bits(c: &BuiltComponent) -> usize {
    c.boolean
        .rows
        .iter()
        .map(|row| row[0].expression.bits())
        .sum()
}

#[test]
fn one_expansion_and_at_most_one_extra_word() {
    // The first scratch access pops the offset. A failed expansion stops there.
    for (vector, scalar) in [(load::ID, scalar_load::ID), (store::ID, scalar_store::ID)] {
        let failed = preview(vector, &[false]);
        let aligned = preview(vector, &[true, true, true, false, true]);
        let mut shifted = vec![true, true, true, false, false];
        if vector == load::ID {
            shifted.push(false); // lower half of the shift range
        }
        let unaligned = preview(vector, &shifted);
        for (c, words) in [(&failed, 0), (&aligned, 4), (&unaligned, 5)] {
            assert_eq!(c.permutation[0].tuples.len(), 1 + words);
            assert_eq!(c.permutation[1].tuples.len(), 2 + words);
        }
        // Each successive unaligned word extends the paid range by one word.
        let separate = preview(scalar, &shifted.repeat(4));
        assert_eq!(separate.permutation[0].tuples.len(), 1 + 8);
        assert!(boolean_bits(&aligned) < boolean_bits(&unaligned));
        assert!(boolean_bits(&unaligned) < boolean_bits(&separate));
    }
}

#[test]
fn bounded_reads_stop_at_the_last_intersecting_word() {
    for (id, limit) in [(rom::ID, 5), (raw::ID, 2)] {
        for words in 0..=limit {
            let mut path = vec![true; words];
            if words < limit {
                path.push(false);
            }
            if id == rom::ID && words > 0 {
                path.insert(1, true); // fewer than four full words available
                if words <= 4 {
                    path.push(false); // unaligned prefix
                }
                path.push(true); // upper half of the shift range
            }
            let c = preview(id, &path);
            // The fixture supplies constant bounds. Each calldata word reads
            // the parent frame and scratch, each ROM word reads one code cell.
            let accesses = if id == rom::ID { words } else { 2 * words };
            assert_eq!(c.permutation[0].tuples.len(), 1 + accesses);
            assert_eq!(c.permutation[1].tuples.len(), 2 + accesses);
        }
    }
    for aligned in [true, false] {
        let mut choices = vec![true, false, aligned];
        if !aligned {
            choices.push(false);
        }
        let full = preview(rom::ID, &choices);
        let words = 4 + usize::from(!aligned);
        assert_eq!(full.permutation[0].tuples.len(), 1 + words);
        assert_eq!(full.permutation[1].tuples.len(), 2 + words);
    }
}
