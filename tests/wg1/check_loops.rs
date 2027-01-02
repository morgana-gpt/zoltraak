//! Compile the generated kernels and both witness passes in one test crate.
extern crate self as affine_kernels;
extern crate self as program;
mod kernels;
mod loops;
// The fixture's advice path was recorded by the wg1 generator.
extern crate self as wg1;
#[path = "wg1.rs"]
mod generated;
mod wg2;

pub use kernels::*;
pub use loops::Target;
use rcs::dsl::build::{Image, Program};

fn recorded_helpers_cross_the_frame_once() {
    let caller = rcs::dsl::build::literal_id!(loops::STEPS; loops::recorded_path);
    for flag in [0, 1] {
        let mut log = vec![];
        let (records, out) = generated::wg1_at::<3>(&mut log, caller, &[5, 12, !1u64, flag]);
        assert_eq!(out, [!5u64, !12u64, 1]);
        assert!(log.is_empty());
        assert_eq!(records.len(), 1);
        let row = &records[0];
        assert!(row.inputs().is_empty());
        // A live pre-fork value occupies the same slot on either path.
        let mut saved = out.to_vec();
        if flag == 0 {
            saved.push(13);
        }
        assert_eq!(row.advice(), saved);
        let written = wg2::write(wg2::allocate(&records, 1, &wg2::BalancedStaticScheduler));
        let expected: &[u64] = if flag == 0 { &[13] } else { &out };
        assert_eq!(&*written.images.witness, expected);
    }
}

fn main() {
    recorded_helpers_cross_the_frame_once();
    deferred_calls_preserve_records();
    let p = Target::build();
    p.install_extraction(&extract().unwrap()).unwrap();
    let _key = rcs::Protocol::vspark(&p, Default::default()).unwrap();
    for (n, bit) in [(0, 0), (2, 1), (4, 0)] {
        let (records, []) = generated::wg1(&mut vec![], &[n, bit, 1]);
        assert_eq!(records.len(), (n + bit + 3) as usize);
        assert_eq!(records.last().unwrap().inputs(), [0x1234, 1, 0]);
        let written = wg2::write(wg2::allocate(&records, 1, &wg2::BalancedStaticScheduler));
        let mut offsets = [0; 3];
        let mut previous = None;
        for record in &records {
            let id = record.component;
            let r = written.components[id];
            let i = offsets[id];
            offsets[id] += 1;
            let start = r.base.witness + i * r.stride.witness;
            let w = &written.images.witness[start..start + r.stride.witness];
            let c = &p.components[id];
            assert!(c.satisfies(w));
            let [send, receive] = [0, 1].map(|side| {
                let stride = r.stride.permutation[side];
                let start = r.base.permutation[side] + i * stride;
                let tuple = &written.images.permutation[side][start..start + stride];
                let image = [Image::Left, Image::Right][side];
                assert_eq!(tuple, c.declaration().evaluate(image, w));
                let mut padded = [0; 3];
                padded[..stride].copy_from_slice(tuple);
                padded
            });
            if let Some(expected) = previous {
                assert_eq!(expected, receive);
            }
            previous = Some(send);
        }
        assert_eq!(offsets, [n as usize + 1, bit as usize + 1, 1]);
    }
    returning(&p);
    #[cfg(feature = "prover")]
    check_returns(&p, &_key);
    // A recursive call per iteration would exhaust the stack.
    let (records, []) = generated::wg1(&mut vec![], &[30_000, 0, 1]);
    assert_eq!(records.len(), 30_003);
}

const START: u64 = (1 << 40) + 8;

fn returning(p: &rcs::dsl::build::BuiltProgram) {
    let caller = rcs::dsl::build::literal_id!(loops::STEPS; loops::resume);
    let run = |n, x| {
        let mut steps = vec![];
        let run = generated::wg1_at::<4>(&mut steps, caller, &[START, 0, 0, 0, n, x, u64::MAX]);
        assert!(steps.into_iter().eq((0..=n).rev()));
        run
    };
    for (n, x) in [(0, 23), (2, u64::MAX), (9, 13)] {
        let (records, out) = run(n, x);
        let initial = (1u128 << 64) + u128::from(x);
        let result = initial + u128::from(n);
        let total = initial + result;
        assert_eq!(
            out,
            [
                total as u64,
                (total >> 64) as u64 & 1,
                result as u64 & 1,
                START + 7
            ]
        );
        assert_eq!(records.len(), n as usize + 10);
        // Frozen outer ticket, advancing step, distinct nested tickets.
        assert_eq!(records[0].inputs(), [START + 2, 10]);
        assert_eq!(records[1].inputs()[4..], [START + 1, 9]);
        assert_eq!(records[2].inputs(), [START + 4, 12]);
        assert_eq!(records[3].inputs()[4..], [START + 1, 11]);
        assert_eq!(records[4].inputs()[3..], [START + 1, 13]);
        assert_eq!(records[5].inputs()[3..], [START + 6]);
        for r in &records[4..6] {
            assert!(r.advice().is_empty());
            let component = &p.components[r.component];
            assert_eq!(component.permutation[0].tuples.len(), 1);
            assert_eq!(component.permutation[1].tuples.len(), 1);
        }
        for (i, r) in records[6..7 + n as usize].iter().enumerate() {
            assert_eq!(r.inputs()[0], n - i as u64);
            assert_eq!(r.inputs()[3..], [START + 6]);
            assert_eq!(r.advice(), [r.inputs()[0]]);
        }
        let answer_id = records[7 + n as usize].component;
        let answer = &p.components[answer_id];
        // The inner call returns a 65-bit value and a bit, with no time lane.
        assert_eq!(records[8 + n as usize].advice().len(), 3);
        let reply = &answer.permutation[0].tuples[0];
        assert_eq!(
            reply
                .iter()
                .map(|lane| lane.expression.bits())
                .collect::<Vec<_>>(),
            [8, 64, 40, 65, 1]
        );
        let written = wg2::write(wg2::allocate(&records, 1, &wg2::BalancedStaticScheduler));
        for (id, layout) in written.components.iter().enumerate() {
            for i in 0..layout.count {
                let offset = layout.base.witness + i * layout.stride.witness;
                let w = &written.images.witness[offset..][..layout.stride.witness];
                let c = &p.components[id];
                assert!(c.satisfies(w));
                if id == answer_id {
                    assert_eq!(c.evaluate(reply[0].expression, w), [2]);
                    assert_eq!(c.evaluate(reply[1].expression, w), [START + 6]);
                    assert_eq!(c.evaluate(reply[2].expression, w), [14]);
                    assert_eq!(c.evaluate_outputs(w).len(), 2);
                }
                for (side, image) in [Image::Left, Image::Right].into_iter().enumerate() {
                    assert_eq!(
                        c.declaration().evaluate(image, w),
                        written.permutation_instance(id, i, side)
                    );
                }
            }
        }
        // Local arithmetic only enforces overflow. The proof below checks replies.
        let root = records.last().unwrap();
        let valid = |time: u64, end: u64| {
            let mut inputs = root.inputs().to_vec();
            inputs[0] = time;
            let mut advice = root.advice().to_vec();
            assert_eq!(advice[3], 14);
            advice[3] = end;
            let rows = [generated::Instance::new(root.component, &inputs, &advice)];
            let w = wg2::write(wg2::allocate(&rows, 1, &wg2::BalancedStaticScheduler));
            p.components[root.component].satisfies(&w.images.witness)
        };
        assert!(valid(START, 9)); // No ticks inside the call.
        assert!(valid(START, 8)); // A rewind passes the local row alone.
        let last = (1 << 40) - 1;
        assert!(!valid(START, last)); // Wrap on the next tick.
        assert!(!valid(START | last, 0)); // Wrap on allocation.
    }
    let (records, out) = run(30_000, 5);
    assert_eq!(records.len(), 30_010);
    assert_eq!(out, [30_010, 0, 1, START + 7]);
}

// Swapping both layers leaves only the inner replies mismatched.
// A forged rewind would reuse the outer ticket on the next tick.
// All local rows must satisfy the constraints in each case.
#[cfg(feature = "prover")]
fn check_returns(p: &rcs::dsl::build::BuiltProgram, key: &rcs::Protocol) {
    let caller = rcs::dsl::build::literal_id!(loops::STEPS; loops::resume);
    let run = |t, x| generated::wg1_at::<4>(&mut vec![], caller, &[t, 0, 0, 0, 2, x, 0]).0;
    let starts = [START, START + (1 << 40)];
    let a = run(starts[0], 3);
    let b = run(starts[1], 10);
    for (swapped_layers, rewind) in [(0, false), (1, false), (2, false), (0, true)] {
        let mut records = vec![];
        for (own, other) in [(&a, &b), (&b, &a)] {
            for (i, r) in own.iter().enumerate() {
                let advice = if own.len() - i <= swapped_layers {
                    other[i].advice()
                } else {
                    r.advice()
                };
                let mut advice = advice.to_vec();
                if rewind && i + 1 == own.len() {
                    advice[3] = 8;
                }
                records.push(generated::Instance::new(r.component, r.inputs(), &advice));
            }
        }
        let w = wg2::write(wg2::allocate(&records, 1, &wg2::BalancedStaticScheduler));
        let frames: Vec<Vec<Vec<u64>>> = w
            .components
            .iter()
            .map(|c| {
                (0..c.count)
                    .map(|i| {
                        let start = c.base.witness + i * c.stride.witness;
                        w.images.witness[start..][..c.stride.witness].to_vec()
                    })
                    .collect()
            })
            .collect();
        for (component, rows) in p.components.iter().zip(&frames) {
            assert!(rows.iter().all(|w| component.satisfies(w)));
        }
        let (header, words) = rcs::protocol::pack_frames(key.program(), &frames).unwrap();
        let st = rcs::Statement {
            counts: w.components.iter().map(|c| c.count as u32).collect(),
            left: starts
                .map(|t| vec![1 | ((caller as u64) << 8), t << 8])
                .into(),
            right: vec![],
            log_inv_rate: 1,
        };
        let proof = key.prove(&st, &header, &words).unwrap();
        assert_eq!(
            key.verify(&st, &header, &proof).is_ok(),
            swapped_layers == 0 && !rewind
        );
    }
}

fn deferred_calls_preserve_records() {
    use generated::{Instance, RecordSink};
    #[derive(Default)]
    struct Cut {
        rows: Vec<Instance>,
        resume: Option<(usize, Vec<u64>)>,
        ends: Vec<usize>,
    }
    impl RecordSink for Cut {
        fn record(&mut self, id: usize, inputs: &[u64], advice: &[u64]) {
            self.rows.record(id, inputs, advice);
        }
        fn defer(&mut self, id: usize, inputs: &[u64]) -> bool {
            assert!(self.resume.is_none());
            self.resume = Some((id, inputs.to_vec()));
            true
        }
        fn root_complete(&mut self) {
            self.ends.push(self.rows.len());
        }
    }

    let inputs = [2, 1, 1];
    let (expected, []) = generated::wg1(&mut vec![], &inputs);
    let mut cut = Cut::default();
    let [] = generated::wg1_into(&mut vec![], &inputs, &mut cut);
    // The root itself always executes. Resume both zero-result tail calls.
    assert_eq!(cut.ends, [3]);
    for _ in 0..2 {
        let (id, args) = cut.resume.take().unwrap();
        let [] = generated::wg1_at_into(&mut vec![], id, &args, &mut cut);
    }
    assert!(cut.resume.is_none());
    assert_eq!(cut.ends, [3, 5, 6]);
    assert_eq!(cut.rows, expected);

    // A call that returns results must run before its caller continues.
    let caller = rcs::dsl::build::literal_id!(loops::STEPS; loops::resume);
    let args = [START, 0, 0, 0, 2, 23, 1];
    let reference = generated::wg1_at::<4>(&mut vec![], caller, &args);
    let mut cut = Cut::default();
    let actual = generated::wg1_at_into::<4>(&mut vec![], caller, &args, &mut cut);
    assert!(cut.resume.is_none());
    assert_eq!(reference, (cut.rows, actual));
}
