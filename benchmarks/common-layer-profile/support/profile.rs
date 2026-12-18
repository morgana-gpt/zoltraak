//! Inclusive and exclusive wall time by entered span path. No worker CPU sums.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

#[derive(Clone, Default)]
pub struct Profile(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    next: u64,
    names: HashMap<u64, &'static str>,
    fields: HashMap<u64, BTreeMap<String, serde_json::Value>>,
    entered: HashMap<std::thread::ThreadId, Vec<Frame>>,
    totals: BTreeMap<&'static str, (usize, f64)>,
    paths: BTreeMap<Vec<&'static str>, (usize, f64, f64)>,
}
struct Frame {
    id: u64,
    start: Instant,
    children_ms: f64,
    path: Vec<&'static str>,
}
impl Profile {
    pub fn report(&self) -> serde_json::Value {
        serde_json::to_value(&self.0.lock().unwrap().totals).unwrap()
    }
    /// Public tracing metadata; separate from wall-time aggregation.
    pub fn field_report(&self) -> serde_json::Value {
        let state = self.0.lock().unwrap();
        let mut entries: Vec<_> = state.fields.iter().filter(|(_, fields)| !fields.is_empty())
            .map(|(&id, fields)| serde_json::json!({"id":id,"name":state.names[&id],"fields":fields}))
            .collect();
        entries.sort_by_key(|entry| entry["id"].as_u64().unwrap());
        serde_json::Value::Array(entries)
    }
    pub fn tree_report(&self) -> serde_json::Value {
        let state = self.0.lock().unwrap();
        assert!(state.entered.values().all(Vec::is_empty));
        let paths: Vec<_> = state.paths.iter().map(|(path, &(calls, inclusive_ms, exclusive_ms))|
            serde_json::json!({"path":path,"calls":calls,"inclusive_ms":inclusive_ms,"exclusive_ms":exclusive_ms})
        ).collect();
        serde_json::to_value(paths).unwrap()
    }
}
#[derive(Default)]
struct Fields(BTreeMap<String, serde_json::Value>);
impl tracing::field::Visit for Fields {
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.0.insert(field.name().to_string(), value.into());
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .insert(field.name().to_string(), format!("{value:?}").into());
    }
}
impl Subscriber for Profile {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_span()
    }
    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let mut state = self.0.lock().unwrap();
        state.next += 1;
        let id = state.next;
        state.names.insert(id, attrs.metadata().name());
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        state.fields.insert(id, fields.0);
        Id::from_u64(id)
    }
    fn record(&self, id: &Id, values: &Record<'_>) {
        let mut fields = Fields::default();
        values.record(&mut fields);
        self.0
            .lock()
            .unwrap()
            .fields
            .entry(id.into_u64())
            .or_default()
            .extend(fields.0);
    }
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {}
    fn enter(&self, id: &Id) {
        let mut state = self.0.lock().unwrap();
        let number = id.into_u64();
        let name = state.names[&number];
        let stack = state
            .entered
            .entry(std::thread::current().id())
            .or_default();
        let mut path = stack
            .last()
            .map_or_else(Vec::new, |parent| parent.path.clone());
        path.push(name);
        stack.push(Frame {
            id: number,
            start: Instant::now(),
            children_ms: 0.,
            path,
        });
    }
    fn exit(&self, id: &Id) {
        let now = Instant::now();
        let mut state = self.0.lock().unwrap();
        let thread = std::thread::current().id();
        let frame = state.entered.get_mut(&thread).unwrap().pop().unwrap();
        assert_eq!(
            frame.id,
            id.into_u64(),
            "entered span paths must be properly nested"
        );
        let elapsed_ms = (now - frame.start).as_secs_f64() * 1000.;
        assert!(elapsed_ms + 1e-8 >= frame.children_ms);
        let name = state.names[&frame.id];
        let total = state.totals.entry(name).or_default();
        total.0 += 1;
        total.1 += elapsed_ms;
        let path = state.paths.entry(frame.path).or_default();
        path.0 += 1;
        path.1 += elapsed_ms;
        path.2 += (elapsed_ms - frame.children_ms).max(0.);
        if let Some(parent) = state.entered.get_mut(&thread).unwrap().last_mut() {
            parent.children_ms += elapsed_ms;
        }
    }
}
