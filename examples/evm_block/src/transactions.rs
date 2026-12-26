//! The serial coordinator owns the block's persistent histories. WG0 only
//! retains first touches and one continuation for each signed transaction.
//! It precomputes signer calls in parallel using the generated decoder.
//! Replay emits ordinary WG1 records. WG2 consumes them in serial order.
mod trie;

use super::*;
use evm::{
    Coordinator,
    block::runner,
    transaction::{buffer, envelope},
};
use rayon::prelude::*;
use witness::{CallMemo, RecordSink};

const RUN: usize = witness::id!(runner::run);
const NEXT: usize = witness::id!(runner::next);

// The root (run or next) starts a transaction synchronously and queues its
// execution. Settlement calls next synchronously, before the caller records
// its own return and drains the remaining transaction-local workers.
struct Segment<'a, R> {
    groups: &'a mut [R],
    phase: usize,
    next: Option<Vec<u64>>,
}

impl<R: RecordSink> RecordSink for Segment<'_, R> {
    #[inline]
    fn record(&mut self, id: usize, inputs: &[u64], advice: &[u64]) {
        self.groups[self.phase].record(id, inputs, advice);
    }

    #[inline]
    fn defer(&mut self, id: usize, inputs: &[u64]) -> bool {
        if id != NEXT {
            return false;
        }
        assert!(
            self.next.is_none(),
            "more than one transaction continuation"
        );
        self.next = Some(inputs.to_vec());
        self.phase = 2;
        true
    }

    fn root_complete(&mut self) {
        if self.phase == 0 {
            self.phase = 1;
        }
    }
}

fn segment(
    state: &mut Coordinator,
    root: usize,
    args: &[u64],
    groups: &mut [impl RecordSink],
) -> Option<Vec<u64>> {
    let mut sink = Segment {
        groups,
        phase: 0,
        next: None,
    };
    let [] = witness::wg1_at_into(state, root, args, &mut sink);
    sink.next
}

#[derive(Clone, Copy)]
struct Discard;

impl RecordSink for Discard {
    #[inline(always)]
    fn record(&mut self, _: usize, _: &[u64], _: &[u64]) {}
}

fn trace<const M: usize>(
    state: &mut Coordinator,
    root: usize,
    args: &[u64],
    memo: &mut CallMemo,
) -> ([u64; M], Option<Vec<u64>>) {
    let mut sink = Segment {
        groups: &mut [Discard; 3],
        phase: 0,
        next: None,
    };
    let result = witness::wg0_at_into(state, root, args, &mut sink, memo);
    (result, sink.next)
}

// Decode only this envelope, using the same publication loop as Buffer::open.
// The caller reads the mainnet chain ID on tick 1, opens the ROM on tick 2,
// and calls decode on tick 3. Only the inner recovery survives this pass.
// A change to any recovery argument, including its clock, forces a real call.
fn signer(state: &Coordinator, extra: u64, index: usize) -> CallMemo {
    let image = 3 + extra + index as u64;
    let tx = runner::START + index as u64;
    let mut memo = CallMemo::new(witness::id!(evm::precompile::signature::recover));
    if tx >= 1 << 24 {
        return memo;
    }
    let Some((mut input, len)) = state.try_isolated_input(image.try_into().unwrap()) else {
        return memo;
    };
    let time = tx << 40;
    let open = [image, 0, len.into(), 0, time | 2];
    let ([], next) = trace(&mut input, witness::id!(buffer::word), &open, &mut memo);
    assert!(next.is_none());
    let decode = [image, len.into(), 1, time | 3, 3];
    // Five 256-bit words, two addresses, twelve scalars and the final step.
    const DECODE_WORDS: usize = 5 * 4 + 2 * 3 + 12 + 1;
    let (_, next) = trace::<DECODE_WORDS>(
        &mut input,
        witness::id!(envelope::decode),
        &decode,
        &mut memo,
    );
    assert!(next.is_none());
    memo
}

fn record_segment(
    state: &mut Coordinator,
    root: usize,
    args: &[u64],
    groups: &mut [writer::SparseRecords; 3],
) -> Option<Vec<u64>> {
    let [head, body, tail] = groups;
    segment(
        state,
        root,
        args,
        &mut [head.sink(), body.sink(), tail.sink()],
    )
}

fn discover(state: &mut Coordinator, args: &[u64; 3]) -> Vec<writer::SparseRecords> {
    let count = usize::try_from(args[0]).unwrap();
    if count <= 1 {
        // No transaction can overlap a predecessor. Still collect by
        // component so WG2 can partition large streams across workers.
        let mut rows = writer::SparseRecords::default();
        let [] = witness::wg1_at_into(state, RUN, args, &mut rows.sink());
        return vec![rows];
    }
    let slots = count
        .checked_add(2)
        .and_then(|n| n.checked_mul(3))
        .expect("transaction group count overflow");
    let mut groups = Vec::new();
    groups.resize_with(slots, writer::SparseRecords::default);
    let (chunks, remainder) = groups.as_chunks_mut::<3>();
    assert!(remainder.is_empty());
    let mut parts = chunks.iter_mut();
    let first = parts.next().unwrap();
    let last = parts.next_back().unwrap();
    let mut start = phase!("Witness prelude", record_segment(state, RUN, args, first))
        .expect("missing block progress");

    // Publish snapshots as soon as possible. The serial pass and the
    // independent WG1 jobs share a fixed number of workers.
    let split = rayon::scope_fifo(|scope| {
        phase!("WG0", {
            let signers: Vec<_> = phase!(
                "WG0 signers",
                (0..count)
                    .into_par_iter()
                    .map(|i| signer(state, args[2], i))
                    .collect()
            );

            for (slots, mut memo) in parts.zip(signers) {
                state.begin_recording();
                let ([], next) = trace(state, NEXT, &start, &mut memo);
                let next = next.expect("missing next transaction");
                let mut replay = state.finish_recording();
                let expected = next.clone();
                scope.spawn_fifo(move |_| {
                    let end = record_segment(&mut replay, NEXT, &start, slots);
                    assert_eq!(
                        end.as_ref(),
                        Some(&expected),
                        "transaction progress mismatch"
                    );
                });
                start = next;
            }
        });
        phase!("Witness postlude", trie::finish(state, &start, last))
    });
    // Let H, B, T denote a synchronous head, queued body and returning tail.
    // Serial order is H₀ B₀ H₁ T₀ B₁ H₂ T₁ … Bₙ Tₙ.
    // Insert the synchronous part of each root immediately before its
    // predecessor's settlement returns. Already queued local workers run
    // before the new root's first queued instruction, exactly as in WG1.
    for pos in (3..groups.len()).step_by(3) {
        groups.swap(pos - 1, pos);
    }
    if let Some(split) = split {
        split.insert(&mut groups);
    }
    groups
}

pub(super) fn generate(
    mut state: Coordinator,
    args: &[u64; 3],
    workers: usize,
    previous: Previous,
) -> Result<writer::Witness> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .stack_size(128 << 20)
        .thread_name(|i| format!("block witness {i}"))
        .build_scoped(
            |thread| thread.run(),
            |pool| {
                pool.install(|| {
                    let groups = phase!("WG1", discover(&mut state, args));
                    phase!("Witness state release", drop(state));
                    #[cfg(feature = "timings")]
                    let allocate = tracing::info_span!("WG2 allocation").entered();
                    let out = writer::write_sparse_groups(&groups, previous.map(|w| *w), |jobs| {
                        #[cfg(feature = "timings")]
                        drop(allocate);
                        phase!("WG2 write", jobs.par_iter_mut().for_each(|job| job.run()));
                    });
                    phase!("Witness row release", groups.into_par_iter().for_each(drop));
                    out
                })
            },
        )
        .map_err(|_| Error::Statement("failed to start witness workers"))
}

#[test]
fn speculative_signers_match_ordered_recovery() {
    // Final witness equality cannot detect a clock drift that only causes
    // memo misses. Compare with an empty memo on the ordinary NEXT path.
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(|| {
            // Three distinct type-1 envelopes, including a storage access list.
            let witness = decode_witness(include_bytes!("../tests/data/requests.json")).unwrap();
            let input =
                Input::from_rlp(include_bytes!("../tests/data/requests.rlp"), witness).unwrap();
            assert_eq!(input.transactions.len(), 3);

            // Prepending all 255 optional headers changes the ROM image, but
            // neither the signing hash nor the transaction clock.
            let mut padded = Coordinator::default();
            for _ in 0..(2 + 255) {
                padded.supply_input(Vec::new());
            }
            for raw in &input.transactions {
                padded.supply_input(raw.clone());
            }
            padded.supply_input(Vec::new());
            assert!(
                signer(&padded, 255, input.transactions.len())
                    .inputs()
                    .is_none()
            );

            let (mut state, args) = input.seed().unwrap();
            let ([], first) = trace(&mut state, RUN, &args, &mut CallMemo::new(usize::MAX));
            let mut start = first.unwrap();
            for index in 0..args[0] as usize {
                let predicted = signer(&state, args[2], index);
                let mut ordered = CallMemo::new(witness::id!(evm::precompile::signature::recover));
                let ([], next) = trace(&mut state, NEXT, &start, &mut ordered);
                let key = ordered.inputs().expect("missing ordered recovery");
                for memo in [predicted, signer(&padded, 255, index)] {
                    assert_eq!(memo.inputs(), Some(key), "transaction {index}");
                    assert_eq!(memo.lookup(key), ordered.lookup(key), "transaction {index}");
                }
                start = next.unwrap();
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
