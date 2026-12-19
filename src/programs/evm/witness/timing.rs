//! Optional caller-thread WG measurements. All spans are inclusive: nested
//! entries are diagnostics, never additional disjoint phases. No witness data
//! or validation result is supplied by this accumulator.
use std::{cell::RefCell, collections::BTreeMap, io::Write, sync::OnceLock, time::Instant};

#[derive(Default, serde::Serialize)]
struct Metric {
    elapsed_ns: u64,
    calls: u64,
}
#[derive(Default)]
struct Context {
    current: Option<Message>,
    shared_setup: BTreeMap<&'static str, Metric>,
}
struct Message {
    run: u64,
    metrics: BTreeMap<&'static str, Metric>,
    counters: BTreeMap<&'static str, u64>,
}
thread_local! {
    static CONTEXT: RefCell<Context> = RefCell::new(Context::default());
}

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("ZOLTRAAK_WG_TIMINGS")
            .is_some_and(|value| value != "0" && !value.is_empty())
    })
}

pub(crate) struct Span {
    name: &'static str,
    started: Option<Instant>,
    shared: bool,
}
pub(crate) fn span(name: &'static str) -> Span {
    Span {
        name,
        started: enabled().then(Instant::now),
        shared: false,
    }
}
pub(crate) fn shared_span(name: &'static str) -> Span {
    Span {
        shared: true,
        ..span(name)
    }
}
impl Drop for Span {
    fn drop(&mut self) {
        let Some(started) = self.started else { return };
        let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            let metrics = if self.shared {
                &mut context.shared_setup
            } else if let Some(message) = &mut context.current {
                &mut message.metrics
            } else {
                return;
            };
            let metric = metrics.entry(self.name).or_default();
            metric.elapsed_ns = metric.elapsed_ns.saturating_add(elapsed);
            metric.calls = metric.calls.saturating_add(1);
        });
    }
}

pub(crate) fn add(name: &'static str, value: usize) {
    if !enabled() {
        return;
    }
    CONTEXT.with(|context| {
        if let Some(message) = &mut context.borrow_mut().current {
            let count = message.counters.entry(name).or_default();
            *count = count.saturating_add(u64::try_from(value).unwrap_or(u64::MAX));
        }
    });
}

/// Counting words visits only frame headers, never their payloads.
pub(crate) fn generated_words(name: &'static str, frames: &[Vec<Vec<u64>>]) {
    if enabled() {
        add(name, frames.iter().flatten().map(Vec::len).sum());
    }
}

pub(crate) struct MessageScope {
    started: Option<Instant>,
    complete: bool,
}
pub(crate) fn message(run: u64) -> MessageScope {
    let active = enabled()
        && CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            if context.current.is_some() {
                return false;
            }
            context.current = Some(Message {
                run,
                metrics: BTreeMap::new(),
                counters: BTreeMap::new(),
            });
            true
        });
    MessageScope {
        started: active.then(Instant::now),
        complete: false,
    }
}
impl MessageScope {
    pub(crate) fn complete(&mut self) {
        self.complete = true;
    }
}
impl Drop for MessageScope {
    fn drop(&mut self) {
        let Some(started) = self.started else { return };
        let elapsed_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            let Some(message) = context.current.take() else { return };
            let summary = serde_json::json!({
                "schema_version":1,"run":message.run,
                "complete_message_returned":self.complete,"message_elapsed_ns":elapsed_ns,
                "timings_inclusive_ns":message.metrics,"counters":message.counters,
                "shared_setup_outside_message_total":context.shared_setup,
                "accounting":"all spans inclusive; nested entries must not be summed with parents",
                "gate_counts":"scheduled raw-gate loop visits; not cryptographic operations",
                "word_counts":"frame_words are regenerated witness u64s including repeated work; rows/cells are resource records",
                "scope":"optional caller-thread WG diagnostic; not a benchmark or validation authority"
            });
            let _ = writeln!(std::io::stderr().lock(), "WG_TIMINGS {summary}");
        });
    }
}
