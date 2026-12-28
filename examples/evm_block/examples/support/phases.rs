//! Accumulate inclusive timings for one synchronous call at a time.
//! Record all threads since both provers and verifiers use worker pools.
use super::NAMES;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tracing::{
    Event, Metadata, Subscriber,
    span::{Attributes, Id, Record},
    subscriber::SetGlobalDefaultError,
};

#[derive(Default)]
pub struct Timers(Mutex<Vec<(usize, Instant, Duration)>>);

pub fn install() -> Result<Arc<Timers>, SetGlobalDefaultError> {
    let timers = Arc::new(Timers::default());
    tracing::subscriber::set_global_default(Arc::clone(&timers))?;
    Ok(timers)
}

impl Timers {
    // All spans have exited and worker jobs have joined before this call.
    pub fn take_ms(&self) -> [f64; NAMES.len()] {
        let mut times = [0.0; NAMES.len()];
        for (index, _, elapsed) in self.0.lock().unwrap().drain(..) {
            times[index] += elapsed.as_secs_f64() * 1000.0;
        }
        times
    }
}

impl Subscriber for Timers {
    fn enabled(&self, meta: &Metadata) -> bool {
        meta.is_span() && NAMES.contains(&meta.name())
    }

    fn new_span(&self, attrs: &Attributes) -> Id {
        let index = NAMES
            .iter()
            .position(|&s| s == attrs.metadata().name())
            .unwrap();
        let mut spans = self.0.lock().unwrap();
        spans.push((index, Instant::now(), Duration::ZERO));
        Id::from_u64(spans.len() as u64)
    }

    fn enter(&self, id: &Id) {
        self.0.lock().unwrap()[id.into_u64() as usize - 1].1 = Instant::now();
    }

    fn exit(&self, id: &Id) {
        let end = Instant::now();
        let mut spans = self.0.lock().unwrap();
        let (_, start, total) = &mut spans[id.into_u64() as usize - 1];
        *total += end.duration_since(*start);
    }

    fn record(&self, _: &Id, _: &Record) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event) {}
}
