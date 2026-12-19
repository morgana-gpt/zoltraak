//! Optional caller-thread timings for the existing top-level prover spans.
//! No events, field values, worker spans or nested span timings are recorded.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    thread::{self, ThreadId},
    time::Instant,
};
use tracing::{
    span::{Attributes, Id, Record},
    subscriber::Interest,
    Event, Metadata, Subscriber,
};

const NAMES: [&str; 8] = [
    "Tiled scatter and linear maps",
    "Tiled commitment",
    "Mul256 reduction",
    "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer",
    "Tiled universal contraction",
    "Initial tiling",
    "Tiled PCS opening",
];

#[derive(Clone)]
pub(super) struct Collector {
    owner: ThreadId,
    state: Arc<Mutex<State>>,
}
#[derive(Default)]
struct State {
    next: u64,
    stages: BTreeMap<u64, usize>,
    entered: Vec<(u64, usize, Instant)>,
    totals: [(u64, u128); 8],
    unbalanced: bool,
}
impl Collector {
    pub(super) fn new() -> Self {
        Self {
            owner: thread::current().id(),
            state: Arc::new(Mutex::new(State::default())),
        }
    }
    pub(super) fn in_scope<T>(&self, action: impl FnOnce() -> T) -> T {
        tracing::subscriber::with_default(self.clone(), action)
    }
    pub(super) fn report(&self, proving_ms: f64) -> Value {
        let state = self.state.lock().unwrap();
        let captured_ms = state
            .totals
            .iter()
            .map(|(_, ns)| *ns as f64 / 1e6)
            .sum::<f64>();
        let stages: Vec<_> = NAMES.iter().zip(&state.totals).map(|(name, (calls, ns))| {
            json!({"name":name,"calls":calls,"inclusive_wall_ms":*ns as f64 / 1e6})
        }).collect();
        json!({
            "scope":"fixed-name top-level spans on the prove_owned caller thread; inclusive wall, not process CPU; no nested spans or field values",
            "stages":stages,
            "captured_stage_wall_ms":captured_ms,
            "unattributed_proving_wall_ms":proving_ms-captured_ms,
            "spans_balanced":!state.unbalanced && state.entered.is_empty(),
            "limitation":"unattributed work and scoped subscriber overhead remain separate; captured non-PCS stages alone are not the entire IOP"
        })
    }
}
impl Subscriber for Collector {
    fn register_callsite(&self, metadata: &'static Metadata<'static>) -> Interest {
        if metadata.is_span() && NAMES.contains(&metadata.name()) {
            // Caller-thread eligibility is dynamic, even for a cached callsite.
            Interest::sometimes()
        } else {
            Interest::never()
        }
    }
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        thread::current().id() == self.owner
            && metadata.is_span()
            && NAMES.contains(&metadata.name())
    }
    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let mut state = self.state.lock().unwrap();
        state.next += 1;
        let id = state.next;
        if thread::current().id() == self.owner {
            if let Some(stage) = NAMES
                .iter()
                .position(|name| *name == attrs.metadata().name())
            {
                state.stages.insert(id, stage);
            }
        }
        // IDs live only in this one prove scope; no attributes are inspected.
        Id::from_u64(id)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {}
    fn enter(&self, id: &Id) {
        if thread::current().id() != self.owner {
            return;
        }
        let mut state = self.state.lock().unwrap();
        if let Some(&stage) = state.stages.get(&id.into_u64()) {
            state.entered.push((id.into_u64(), stage, Instant::now()));
        }
    }
    fn exit(&self, id: &Id) {
        if thread::current().id() != self.owner {
            return;
        }
        let now = Instant::now();
        let mut state = self.state.lock().unwrap();
        if !state.stages.contains_key(&id.into_u64()) {
            return;
        }
        let Some((entered, stage, start)) = state.entered.pop() else {
            state.unbalanced = true;
            return;
        };
        if entered != id.into_u64() {
            state.unbalanced = true;
            return;
        }
        if state.entered.is_empty() {
            let total = &mut state.totals[stage];
            total.0 += 1;
            total.1 += (now - start).as_nanos();
        }
    }
}
