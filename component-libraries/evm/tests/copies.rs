//! Check the copy paths against the actual call and memory conventions.
mod common;

use common::Fixture;
use evm::{COPIES, Context, HOT_WIDTHS, bytes::copy};
use rcs::dsl::build::*;

#[component(wtns_inputs = HOT_WIDTHS, unconstr_inputs = [256, 256, 256])]
fn mcopy(b: &mut Builder<Fixture>) {
    let [dst, src, len] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let mut ctx = Context::receive(b);
    let _ok = ctx.try_charge_words(len, 3) && ctx.try_mcopy(dst, src, len);
    b.wtns_return([]);
}

#[component(wtns_inputs = HOT_WIDTHS, unconstr_inputs = [256, 256, 256])]
fn returndata(b: &mut Builder<Fixture>) {
    let [dst, src, len] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let mut ctx = Context::receive(b);
    let _ok = ctx.returndata().try_copy_to_memory(dst, src, len);
    b.wtns_return([]);
}

component_registry!(ACCESS: [mcopy, returndata, ...COPIES]);

fn path(id: &'static str, choices: &[bool], accesses: usize) -> BuiltComponent {
    let c = ACCESS.target(id).preview(&Fixture, choices).unwrap();
    for side in &c.permutation {
        // One incoming call and one successor, in addition to the accesses.
        assert_eq!(side.tuples.len(), accesses + 1);
    }
    c
}

#[test]
fn guard_paths_do_no_copy_work() {
    for (id, paths) in [
        (
            mcopy::ID,
            &[&[false][..], &[true, false], &[true, true, false, false]][..],
        ),
        (
            returndata::ID,
            &[&[false][..], &[true, false], &[true, true, false, true]][..],
        ),
    ] {
        for &choices in paths {
            let c = ACCESS.target(id).preview(&Fixture, choices).unwrap();
            assert!(c.permutation[0].tuples.is_empty());
            assert_eq!(c.permutation[1].tuples.len(), 1);
        }
    }
    for (id, copy) in [(mcopy::ID, true), (returndata::ID, false)] {
        for small in [true, false] {
            // Expansion ran out of gas. No copy request goes out.
            let c = ACCESS
                .target(id)
                .preview(&Fixture, &[true, true, true, small, true])
                .unwrap();
            assert!(c.permutation[0].tuples.is_empty());
            assert_eq!(c.permutation[1].tuples.len(), 1);
        }
        for fee in [&[false][..], &[true, true, false], &[true, false, false]] {
            let choices = [&[true, true][..], fee, &[copy]].concat();
            let c = ACCESS.target(id).preview(&Fixture, &choices).unwrap();
            assert_eq!(c.permutation[0].tuples.len(), 1);
            assert_eq!(c.permutation[1].tuples.len(), 2);
            let reply = &c.permutation[1].tuples[0];
            assert!(reply.iter().map(|v| v.expression.bits()).eq([8, 64, 40]));
        }
    }
    path(copy::copy_done::ID, &[], 0);
}

#[test]
fn mcopy_touches_only_intersecting_words() {
    for (choices, reads, writes) in [
        (&[true, false, true][..], 4, 4),
        (&[true, false, false], 5, 4),
        (&[true, true, true], 1, 1),
        (&[true, true, false], 2, 1),
        (&[false, false], 1, 1),
        (&[false, true], 2, 1),
    ] {
        let c = path(copy::mcopy_step::ID, choices, reads + writes);
        for access in &c.permutation[0].tuples[..reads + writes] {
            assert!(
                access
                    .iter()
                    .map(|v| v.expression.bits())
                    .eq([8, 24, 32, 40, 256])
            );
        }
    }
}

#[test]
fn view_copies_stop_reading_at_the_end_and_keep_writing_zeroes() {
    for (id, cost) in [
        (copy::calldata_step::ID, 2),
        (copy::returndata_step::ID, 2),
        (copy::frame_step::ID, 1),
        (copy::rom_step::ID, 1),
        (copy::image_step::ID, 1),
    ] {
        // The default adapter reads a frame and a scratch word. A resolved
        // frame or ROM needs only the word. Pure padding needs neither.
        for (start, words) in [(&[false][..], 1), (&[true, true], 1), (&[true, false], 4)] {
            if start[0] {
                for aligned in [true, false] {
                    let choices = [start, &[true, false, aligned]].concat();
                    let reads = words + usize::from(!aligned);
                    path(id, &choices, words + cost * reads);
                }
            }
            for reads in 0..=words + 1 {
                let mut choices = start.to_vec();
                if start[0] && reads != 0 {
                    choices.push(true); // short whole-word window
                }
                choices.extend(std::iter::repeat_n(true, reads));
                if reads <= words {
                    choices.push(false);
                }
                path(id, &choices, words + cost * reads);
            }
        }
    }
}

#[test]
fn four_word_step_saves_witness_space_for_both_source_alignments() {
    for aligned in [true, false] {
        let extra = usize::from(!aligned);
        let one = path(copy::mcopy_step::ID, &[true, true, aligned], 2 + extra);
        let four = path(copy::mcopy_step::ID, &[true, false, aligned], 8 + extra);
        assert!(four.frame_words() < 4 * one.frame_words());
        assert!(four.boolean.layout.bits < 4 * one.boolean.layout.bits);
    }
}
