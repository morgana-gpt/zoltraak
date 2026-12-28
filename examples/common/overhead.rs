//! One-thread, paired phase measurements for the tiny example traces.
use rcs::dsl::build::Program;
use std::{hint::black_box, time::Instant};
use witness::Instance;
#[cfg(feature = "no-alloc")]
#[path = "no_alloc.rs"]
mod no_alloc;

pub type Trace = (Vec<Instance>, [u64; crate::OUTPUTS]);
type Input = <program::Target as Program>::Inputs;
const BATCH: usize = 64;
const REPEATS: usize = 256;
const SAMPLES: usize = 10;
const LABELS: [&str; 7] = [
    "native",
    "native+records",
    "WG1",
    "native writer",
    "WG2",
    "allocation",
    "end-to-end",
];

pub fn record(component: usize, inputs: &[u64], advice: &[u64]) -> Instance {
    Instance::new(component, inputs, advice)
}

fn wg1(input: Input) -> Trace {
    witness::wg1(&mut Default::default(), &input)
}

fn allocate(records: &[Instance]) -> writer::Prepared<'_> {
    writer::allocate(records, 1, &writer::BalancedStaticScheduler)
}

fn verify(input: Input) -> Trace {
    let trace = wg1(input);
    assert_eq!(crate::native(input).as_slice(), trace.1);
    assert_eq!(crate::discover(input), trace);
    let expected = writer::write(allocate(&trace.0));
    // Two different fills catch missing stores even when the expected value is zero.
    for sentinel in [0, u64::MAX] {
        let mut actual = writer::write(allocate(&trace.0));
        actual.images = actual.images.map(|mut words| {
            words.fill(sentinel);
            words
        });
        crate::write(&trace.0, &mut actual);
        assert_eq!(actual.images, expected.images);
    }
    trace
}

// Match the trace lifetime of the end-to-end runner, including destruction.
fn repeated<T>(n: usize, mut f: impl FnMut() -> T) -> f64 {
    let start = Instant::now();
    for _ in 0..n {
        black_box(f());
    }
    nanos(start.elapsed(), n)
}

// Keep allocations alive until the clock stops, as for the writer batches.
fn allocation(records: &[Instance]) -> f64 {
    let mut results = Vec::with_capacity(BATCH);
    let mut elapsed = std::time::Duration::ZERO;
    for _ in 0..REPEATS {
        let start = Instant::now();
        for _ in 0..BATCH {
            results.push(allocate(black_box(records)));
        }
        black_box(&results);
        elapsed += start.elapsed();
        results.clear();
    }
    nanos(elapsed, BATCH * REPEATS)
}

fn nanos(elapsed: std::time::Duration, n: usize) -> f64 {
    elapsed.as_secs_f64() * 1e9 / n as f64
}

fn writers(records: &[Instance], generated: bool) -> f64 {
    let mut prepared = Vec::with_capacity(BATCH);
    let mut results = Vec::with_capacity(BATCH);
    let mut elapsed = std::time::Duration::ZERO;
    for _ in 0..REPEATS {
        for _ in 0..BATCH {
            prepared.push(allocate(records));
        }
        // The handwritten writer uses initialized slices. Obtain matching
        // destinations before its timer, keeping the same batch working set.
        if !generated {
            for p in prepared.drain(..) {
                results.push(writer::write(p));
            }
        }
        let start = Instant::now();
        if generated {
            for p in black_box(&mut prepared).drain(..) {
                results.push(writer::write(p));
            }
        } else {
            for dst in &mut results {
                crate::write(black_box(records), black_box(dst));
            }
        }
        black_box(&results);
        elapsed += start.elapsed();
        results.clear();
    }
    nanos(elapsed, BATCH * REPEATS)
}

fn sample(phase: usize, input: Input, records: &[Instance]) -> f64 {
    let n = BATCH * REPEATS;
    match phase {
        0 => repeated(n * 64, || crate::native(black_box(input))),
        1 => repeated(n, || crate::discover(black_box(input))),
        2 => repeated(n, || wg1(black_box(input))),
        3 | 4 => writers(records, phase == 4),
        5 => allocation(records),
        6 => repeated(n, || {
            let (records, outputs) = wg1(black_box(input));
            (outputs, writer::write(allocate(&records)))
        }),
        _ => unreachable!(),
    }
}

fn report(label: &str, samples: [f64; SAMPLES]) {
    let mean = samples.iter().sum::<f64>() / SAMPLES as f64;
    let variance = samples.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (SAMPLES - 1) as f64;
    println!("{label:20} {mean:10.2} ± {:8.2}", variance.sqrt());
}

// Compare descriptions on the same packed records. Build, extraction and
// loading stay outside the timer. Each trace evaluates all eight images.
fn compare_maps(records: &[Instance]) {
    use rcs::dsl::build::vspark::IMAGES;
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    let programs = [
        built.lower_vspark_flat(),
        built.lower_vspark_scoped(),
        witness::vspark::PROGRAM.load(),
    ];
    let labels = ["flat", "scoped", "recursive"];
    assert_eq!(programs[2].stats(), witness::vspark::PROGRAM.stats());
    let result = writer::write(allocate(records));
    let mut instances = Vec::new();
    for (id, range) in result.components.iter().enumerate() {
        for j in 0..range.count {
            let start = range.base.witness + j * range.stride.witness;
            instances.push((
                id,
                &result.images.witness[start..start + range.stride.witness],
            ));
        }
    }
    let evaluate = |i: usize| {
        for &(id, w) in &instances {
            for image in IMAGES {
                black_box(programs[i].evaluate(id, image, black_box(w)));
            }
        }
    };
    for (i, p) in programs.iter().enumerate() {
        println!("V-SPARK {} {:?}", labels[i], p.stats());
        evaluate(i);
    }
    let mut timings = [[0.; SAMPLES]; 3];
    for j in 0..SAMPLES {
        for offset in 0..3 {
            let i = (j + offset) % 3;
            timings[i][j] = repeated(REPEATS, || evaluate(i));
        }
    }
    for (name, times) in labels.into_iter().zip(timings) {
        report(&format!("evaluate {name}"), times);
    }
}

pub fn run() {
    let input = program::Target::inputs();
    let trace = verify(input);
    assert_eq!(witness::generate(), trace);
    for other in crate::CHECKS {
        verify(other);
    }
    println!(
        "{}: verified trace of {} component(s), ns/trace, mean ± sample SD, {SAMPLES} paired batches",
        env!("CARGO_PKG_NAME"),
        trace.0.len()
    );
    #[cfg(feature = "no-alloc")]
    {
        // Count outside the timing run. Include reallocation calls.
        let (_, native) = no_alloc::measure(|| black_box(crate::discover(black_box(input))));
        let (generated, discovery) = no_alloc::measure(|| black_box(wg1(black_box(input))));
        let ((direct, root), returned_array) =
            no_alloc::measure(|| witness::wg1(&mut Default::default(), &black_box(input)));
        assert_eq!(direct, generated.0);
        assert_eq!(root.as_slice(), generated.1);
        let (prepared, allocation) = no_alloc::measure(|| allocate(&generated.0));
        black_box(no_alloc::check(|| writer::write(prepared)));
        println!(
            "allocation calls per trace: native+records {native}, WG1 {discovery} ({returned_array} direct entrypoint), allocation {allocation}, WG2 0"
        );
    }
    compare_maps(&trace.0);
    let mut samples = [[0.; LABELS.len()]; SAMPLES];
    for phase in 0..LABELS.len() {
        sample(phase, input, &trace.0);
    }
    for (i, row) in samples.iter_mut().enumerate() {
        // Alternate the order within each pair to reduce drift bias.
        for j in 0..LABELS.len() {
            let phase = if i % 2 == 0 { j } else { LABELS.len() - 1 - j };
            row[phase] = sample(phase, input, &trace.0);
        }
    }
    for (j, label) in LABELS.iter().enumerate() {
        report(label, samples.map(|s| s[j]));
    }
    report("WG1 - native+records", samples.map(|s| s[2] - s[1]));
    report("WG2 - native writer", samples.map(|s| s[4] - s[3]));
}

/// Measure an additional component with a native output and identical records.
#[allow(dead_code)]
pub fn component<const I: usize, const M: usize>(
    label: &str,
    id: usize,
    input: [u64; I],
    evaluate: impl Fn([u64; I]) -> [u64; M],
) {
    let native = |args: [u64; I]| (vec![record(id, &args, &[])], evaluate(args));
    let generate = |args: [u64; I]| witness::wg1_at::<M>(&mut Default::default(), id, &args);
    let trace = native(input);
    assert_eq!(generate(input), trace);
    let (records, _) = trace;
    #[cfg(feature = "no-alloc")]
    {
        let prepared = writer::allocate(&records, 1, &writer::BalancedStaticScheduler);
        no_alloc::check(|| writer::write(prepared));
    }
    println!("{label}, ns/trace");
    let sample = |phase| match phase {
        0 => repeated(BATCH * REPEATS, || native(black_box(input))),
        1 => repeated(BATCH * REPEATS, || generate(black_box(input))),
        _ => writers(&records, true),
    };
    for i in 0..3 {
        sample(i);
    }
    let mut samples = [[0.; 3]; SAMPLES];
    for (i, row) in samples.iter_mut().enumerate() {
        for j in 0..3 {
            let phase = (i + j) % 3;
            row[phase] = sample(phase);
        }
    }
    for (i, label) in ["native+records", "WG1", "WG2"].iter().enumerate() {
        report(label, samples.map(|s| s[i]));
    }
}
