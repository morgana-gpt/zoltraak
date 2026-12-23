//! Contiguous records for independent batches of synchronous roots. Each
//! producer appends directly to one stream per component in discovery order.
use super::*;
use crate::discovery::RecordSink;

pub struct Records<const C: usize> {
    streams: [Stream; C],
}

#[derive(Default)]
pub struct Stream {
    count: usize,
    inputs: usize,
    stride: usize,
    words: Vec<u64>,
}

impl<const C: usize> Default for Records<C> {
    fn default() -> Self {
        Self {
            streams: array::from_fn(|_| Stream::default()),
        }
    }
}

impl<const C: usize> Records<C> {
    /// Reserve initial storage from estimated instances per root.
    /// Hints never constrain record counts. Appending beyond capacity grows normally.
    pub fn reserve_initial(
        &mut self,
        record_words: &[usize; C],
        hints: &[(usize, usize)],
        roots: usize,
    ) {
        for &(id, instances) in hints {
            let words = instances
                .checked_mul(roots)
                .and_then(|n| n.checked_mul(record_words[id]))
                .expect("WG1 allocation hint size overflow");
            let stream = &mut self.streams[id];
            if words > stream.words.capacity() {
                stream
                    .words
                    .reserve(words.saturating_sub(stream.words.len()));
            }
        }
    }

    pub fn clear(&mut self) {
        for stream in &mut self.streams {
            stream.words.clear();
            stream.count = 0;
        }
    }
}

impl<const C: usize> RecordSink for Records<C> {
    #[inline]
    fn record(&mut self, component: usize, inputs: &[u64], advice: &[u64]) {
        let s = &mut self.streams[component];
        let stride = inputs.len() + advice.len();
        if s.count == 0 {
            s.inputs = inputs.len();
            s.stride = stride;
        } else {
            assert_eq!(
                (s.inputs, s.stride),
                (inputs.len(), stride),
                "record shape changed"
            );
        }
        s.count = s.count.checked_add(1).expect("record count overflow");
        s.words.extend_from_slice(inputs);
        s.words.extend_from_slice(advice);
    }
}

impl Stream {
    pub fn rows(&self) -> impl Iterator<Item = (&[u64], &[u64])> {
        // Zero-word components also have a meaningful invocation count.
        (0..self.count).map(move |i| {
            let start = i * self.stride;
            self.words[start..start + self.stride].split_at(self.inputs)
        })
    }
}

type Kernel<S> = fn(&S, usize, &Stream, Destinations<'_>);

/// One disjoint output slice. The application may run jobs in any order.
pub struct Job<'a, S = ()> {
    state: &'a S,
    id: usize,
    records: &'a Stream,
    destinations: Option<Destinations<'a>>,
    write: Kernel<S>,
    complete: bool,
}

impl<S> Job<'_, S> {
    pub fn run(&mut self) {
        let dst = self.destinations.take().expect("WG2 job already started");
        (self.write)(self.state, self.id, self.records, dst);
        self.complete = true;
    }
}

/// Partition outputs in component order, then in the original order of
/// producer groups. Only the generated caller can mark the buffers initialized.
pub fn write<const C: usize, S>(
    state: &S,
    layouts: &[Layout; C],
    groups: &[Records<C>],
    previous: Option<Images<Box<[u64]>>>,
    schedule: impl FnOnce(&mut [Job<'_, S>]),
    kernel: Kernel<S>,
) -> ([ComponentRange; C], Buffers) {
    let counts = array::from_fn(|i| {
        groups
            .iter()
            .try_fold(0usize, |n, g| n.checked_add(g.streams[i].count))
            .expect("record count overflow")
    });
    let (components, total) = ranges(layouts, counts);
    let mut buffers = Buffers::new(total, previous);
    let mut dst = buffers.borrow();
    let mut jobs = Vec::with_capacity(C * groups.len());
    for (id, &stride) in layouts.iter().enumerate() {
        for group in groups {
            let records = &group.streams[id];
            if records.count != 0 {
                let size = Layout::ZERO.advance(stride, records.count);
                jobs.push(Job {
                    state,
                    id,
                    records,
                    destinations: Some(dst.take(size)),
                    write: kernel,
                    complete: false,
                });
            }
        }
    }
    assert!(dst.is_empty());
    schedule(&mut jobs);
    assert!(
        jobs.iter().all(|job| job.complete),
        "incomplete WG2 schedule"
    );
    (components, buffers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_hints_allow_underestimates_and_missing_components() {
        let mut records = Records::<3>::default();
        records.reserve_initial(&[3, 1, 0], &[(0, 1), (2, 100)], 2);
        assert!(records.streams[0].words.capacity() >= 6);
        assert_eq!(records.streams[0].count, 0);
        assert_eq!(records.streams[1].words.capacity(), 0);
        assert_eq!(records.streams[2].words.capacity(), 0);
        for i in 0..20 {
            records.record(0, &[i, i + 1], &[i + 2]);
            records.record(1, &[i], &[]);
            records.record(2, &[], &[]);
        }
        for (i, (inputs, advice)) in records.streams[0].rows().enumerate() {
            assert_eq!(inputs, &[i as u64, i as u64 + 1]);
            assert_eq!(advice, &[i as u64 + 2]);
        }
        assert_eq!(records.streams[1].rows().count(), 20);
        assert_eq!(records.streams[2].rows().count(), 20);
        let capacity = records.streams[0].words.capacity();
        records.reserve_initial(&[3, 1, 0], &[(0, 100)], 1);
        assert!(records.streams[0].words.capacity() >= 300);
        assert!(records.streams[0].words.capacity() >= capacity);
        assert_eq!(records.streams[0].count, 20);
    }
    #[test]
    fn overestimated_hint_allocates_once_without_creating_records() {
        let mut records = Records::<1>::default();
        records.reserve_initial(&[3], &[(0, 100)], 1);
        let capacity = records.streams[0].words.capacity();
        assert_eq!(records.streams[0].rows().count(), 0);
        for i in 0..10 {
            records.record(0, &[i], &[i + 1, i + 2]);
        }
        assert_eq!(records.streams[0].words.capacity(), capacity);
        assert_eq!(records.streams[0].rows().count(), 10);
    }
}
