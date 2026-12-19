//! Inclusive/exclusive wall paths, with optional nonoverlapping root process CPU.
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
    root_cpu: Option<RootCpu>,
}
struct Frame {
    id: u64,
    start: Instant,
    children_ms: f64,
    path: Vec<&'static str>,
    root_cpu_start: Option<u128>,
}
// Kept behind an opt-in bench feature so existing users of this shared file
// neither require a new --extern nor sample any CPU clock by default.
fn process_cpu_ns() -> Result<u128, String> {
    #[cfg(all(feature = "root-process-cpu", target_os = "linux"))]
    {
        let mut value = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: value is initialized and writable for exactly one timespec.
        let rc = unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut value) };
        if rc != 0 || value.tv_sec < 0 || !(0..1_000_000_000).contains(&value.tv_nsec) {
            return Err("root process CPU clock failed or returned invalid time".into());
        }
        Ok(value.tv_sec as u128 * 1_000_000_000 + value.tv_nsec as u128)
    }
    #[cfg(not(all(feature = "root-process-cpu", target_os = "linux")))]
    {
        Err("root process CPU capture requires Linux and feature=root-process-cpu".into())
    }
}
#[derive(Default)]
struct RootCpu {
    active: Option<(std::thread::ThreadId, u64)>,
    totals: BTreeMap<&'static str, (usize, u128)>,
    errors: Vec<String>,
}
impl RootCpu {
    fn enter(&mut self, thread: std::thread::ThreadId, id: u64) -> Option<u128> {
        if self.active.is_some() {
            self.errors
                .push("overlapping root spans cannot have additive process CPU".into());
            return None;
        }
        self.active = Some((thread, id));
        match process_cpu_ns() {
            Ok(value) => Some(value),
            Err(error) => {
                self.errors.push(error);
                None
            }
        }
    }
    fn exit(
        &mut self,
        thread: std::thread::ThreadId,
        id: u64,
        name: &'static str,
        start: Option<u128>,
    ) {
        if self.active != Some((thread, id)) {
            self.errors
                .push("root CPU enter/exit identity differs".into());
            return;
        }
        self.active = None;
        let Some(start) = start else {
            return;
        };
        let end = match process_cpu_ns() {
            Ok(value) => value,
            Err(error) => {
                self.errors.push(error);
                return;
            }
        };
        let Some(elapsed) = end.checked_sub(start) else {
            self.errors.push("root process CPU clock regressed".into());
            return;
        };
        let total = self.totals.entry(name).or_default();
        match (total.0.checked_add(1), total.1.checked_add(elapsed)) {
            (Some(calls), Some(cpu)) => *total = (calls, cpu),
            _ => self.errors.push("root CPU accumulation overflow".into()),
        }
    }
}
impl Profile {
    /// Opt-in only. Process CPU includes all threads and spin/wait execution;
    /// it does not distinguish useful arithmetic from scheduler overhead.
    #[allow(dead_code)]
    pub fn with_root_process_cpu() -> Result<Self, String> {
        if !cfg!(all(feature = "root-process-cpu", target_os = "linux")) {
            return Err("root process CPU capture was not compiled for Linux".into());
        }
        Ok(Self(Arc::new(Mutex::new(State {
            root_cpu: Some(RootCpu::default()),
            ..State::default()
        }))))
    }
    /// Only root intervals are sampled; concurrent roots reject the report.
    /// Existing report/tree_report/field_report output is unchanged.
    #[allow(dead_code)]
    pub fn root_process_cpu_report(&self) -> Result<serde_json::Value, String> {
        let state = self.0.lock().unwrap();
        let cpu = state
            .root_cpu
            .as_ref()
            .ok_or("root CPU capture is disabled")?;
        if cpu.active.is_some() || state.entered.values().any(|stack| !stack.is_empty()) {
            return Err("root CPU report requested with entered spans".into());
        }
        if !cpu.errors.is_empty() {
            return Err(cpu.errors.join("; "));
        }
        let roots = state
            .paths
            .iter()
            .filter(|(path, _)| path.len() == 1)
            .collect::<Vec<_>>();
        if roots.is_empty() || roots.len() != cpu.totals.len() {
            return Err("root CPU and wall inventories differ".into());
        }
        let mut rows = Vec::with_capacity(roots.len());
        let mut total_cpu = 0u128;
        let mut total_wall = 0.;
        for (path, &(calls, wall, _)) in roots {
            let &(cpu_calls, cpu_ns) = cpu.totals.get(path[0]).ok_or("root CPU path missing")?;
            if calls != cpu_calls {
                return Err("root CPU and wall call counts differ".into());
            }
            total_cpu = total_cpu
                .checked_add(cpu_ns)
                .ok_or("root CPU report sum overflow")?;
            total_wall += wall;
            let cpu_ms = cpu_ns as f64 / 1_000_000.;
            rows.push(
                serde_json::json!({"path":path,"calls":calls,"inclusive_wall_ms":wall,
                "process_cpu_ms":cpu_ms,"average_busy_cores":(wall>0.).then(||cpu_ms/wall)}),
            );
        }
        Ok(
            serde_json::json!({"clock":"CLOCK_PROCESS_CPUTIME_ID","nonoverlapping_roots_only":true,
            "nested_cpu_summed":false,"roots":rows,"root_wall_sum_ms":total_wall,
            "root_process_cpu_sum_ms":total_cpu as f64 / 1_000_000.,
            "scope":"process-wide CPU over nonoverlapping root enter/exit intervals; includes spinning and all pools, not useful-work utilization; clock/locking overhead included; diagnostic only"}),
        )
    }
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
        let thread = std::thread::current().id();
        let mut path = state
            .entered
            .get(&thread)
            .and_then(|stack| stack.last())
            .map_or_else(Vec::new, |parent| parent.path.clone());
        path.push(name);
        let root_cpu_start = if path.len() == 1 {
            state
                .root_cpu
                .as_mut()
                .and_then(|cpu| cpu.enter(thread, number))
        } else {
            None
        };
        let stack = state.entered.entry(thread).or_default();
        stack.push(Frame {
            id: number,
            start: Instant::now(),
            children_ms: 0.,
            path,
            root_cpu_start,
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
        if frame.path.len() == 1 {
            if let Some(cpu) = &mut state.root_cpu {
                cpu.exit(thread, frame.id, name, frame.root_cpu_start);
            }
        }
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
