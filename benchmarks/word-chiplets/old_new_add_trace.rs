//! Source-neutral tracing of the frozen paired proof fixture.
//! Span samples are diagnostic observations, not replacement benchmark medians.
#[path = "old_new_add.rs"]
mod fixture;

use rcs::verifier::pack_frames;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}},
    time::Instant,
};
use tracing::{Event, Metadata, Subscriber, span::{Attributes, Id, Record}};

#[derive(Default)]
struct Totals { calls: usize, inclusive_ns: u128, exclusive_ns: u128 }
#[derive(Default)]
struct Collected {
    names: BTreeMap<u64, &'static str>,
    totals: BTreeMap<&'static str, Totals>,
}
#[derive(Clone, Default)]
struct DiagnosticTrace { next: Arc<AtomicU64>, data: Arc<Mutex<Collected>> }
struct Active { id: u64, name: &'static str, start: Instant, child_ns: u128 }
thread_local! { static ACTIVE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) }; }
impl Subscriber for DiagnosticTrace {
    fn enabled(&self, _: &Metadata<'_>) -> bool { true }
    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.data.lock().unwrap().names.insert(id, attrs.metadata().name());
        Id::from_u64(id)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {}
    fn enter(&self, id: &Id) {
        let name = self.data.lock().unwrap().names[&id.into_u64()];
        ACTIVE.with(|stack| stack.borrow_mut().push(Active {
            id: id.into_u64(), name, start: Instant::now(), child_ns: 0,
        }));
    }
    fn exit(&self, id: &Id) {
        let (name, inclusive_ns, exclusive_ns) = ACTIVE.with(|stack| {
            let mut stack = stack.borrow_mut();
            let active = stack.pop().expect("span exit without entry");
            assert_eq!(active.id, id.into_u64(), "non-nested traced span");
            let ns = active.start.elapsed().as_nanos();
            if let Some(parent) = stack.last_mut() { parent.child_ns += ns; }
            (active.name, ns, ns.saturating_sub(active.child_ns))
        });
        let mut data = self.data.lock().unwrap();
        let total = data.totals.entry(name).or_default();
        total.calls += 1;
        total.inclusive_ns += inclusive_ns;
        total.exclusive_ns += exclusive_ns;
    }
}
impl DiagnosticTrace {
    fn reset(&self) { self.data.lock().unwrap().totals.clear(); }
    fn snapshot(&self) -> Value {
        let data = self.data.lock().unwrap();
        json!(data.totals.iter().map(|(name, total)| json!({
            "name": name, "calls": total.calls,
            "inclusive_ms": total.inclusive_ns as f64 / 1e6,
            "exclusive_ms": total.exclusive_ns as f64 / 1e6,
        })).collect::<Vec<_>>())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 { return Err("OUT BASELINE_MEASURED_DIR".into()); }
    let out = PathBuf::from(&args[0]);
    let baseline = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let trace = DiagnosticTrace::default();
    tracing::subscriber::set_global_default(trace.clone())?;
    let count = 65536;
    let (old, old_metadata) = fixture::old_key()?;
    let (word, word_metadata) = fixture::word_key(count)?;
    let public = fixture::statement(count);
    let (frames, checksum, generation_ms) = fixture::witness(count, 1);
    let expected_old = std::fs::read(baseline.join(format!("old_n{count}.proof")))?;
    let expected_word = std::fs::read(baseline.join(format!("word_n{count}.proof")))?;
    let mut samples = vec![];
    for repetition in 0..4 {
        // Alternate backend order to avoid systematically privileging one cache state.
        for backend in if repetition % 2 == 0 { ["old", "word"] } else { ["word", "old"] } {
            trace.reset();
            let started = Instant::now();
            let (proof, packing_ms, profile, header) = if backend == "old" {
                let pack_started = Instant::now();
                let (header, packed) = pack_frames(old.program(), &frames, vec![])?;
                let packing_ms = pack_started.elapsed().as_secs_f64() * 1000.;
                let proof = old.prove_owned(&public, &header, packed)?;
                (proof, Some(packing_ms), Value::Null, Some(header))
            } else {
                let (proof, profile) = word.prove_profiled(&frames)?;
                (proof, None, serde_json::to_value(profile)?, None)
            };
            let outer_ms = started.elapsed().as_secs_f64() * 1000.;
            let spans = trace.snapshot();
            assert_eq!(proof, if backend == "old" { &expected_old } else { &expected_word }[..],
                "tracing changed the retained complete proof bytes");
            let started = Instant::now();
            assert!(if let Some(header) = header { old.verify(&public, &header, &proof) } else { word.verify(&proof) });
            let verify_ms = started.elapsed().as_secs_f64() * 1000.;
            samples.push(json!({"backend":backend,"repetition":repetition,"warmup":repetition==0,
                "outer_prove_ms":outer_ms,"packing_ms":packing_ms,"verify_ms":verify_ms,
                "profile":profile,"spans":spans,"proof_bytes":proof.len(),
                "accepted":true,"byte_identical_to_baseline":true}));
        }
    }
    std::fs::write(out.join("trace.json"), serde_json::to_vec_pretty(&json!({
        "scope":"frozen source-neutral old/new stage diagnostic, not benchmark medians",
        "count":count,"salt":1,"workers":parallel::num_threads(),"rayon_threads":rayon::current_num_threads(),
        "allocator":"system","fixture_checksum_noncryptographic":checksum,"witness_generation_ms":generation_ms,
        "old_key":old_metadata,"word_key":word_metadata,"samples":samples,
    }))?)?;
    println!("{}", json!({"complete_proofs":8,"all_verified":true,"all_byte_identical":true}));
    Ok(())
}
