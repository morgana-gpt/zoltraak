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

type Kernel = fn(usize, &Stream, Destinations<'_>);

/// One disjoint output slice. The application may run jobs in any order.
pub struct Job<'a> {
    id: usize,
    records: &'a Stream,
    destinations: Option<Destinations<'a>>,
    write: Kernel,
    complete: bool,
}

impl Job<'_> {
    pub fn run(&mut self) {
        let dst = self.destinations.take().expect("WG2 job already started");
        (self.write)(self.id, self.records, dst);
        self.complete = true;
    }
}

/// Partition outputs in component order, then in the original order of
/// producer groups. Only the generated caller can mark the buffers initialized.
pub fn write<const C: usize>(
    layouts: &[Layout; C],
    groups: &[Records<C>],
    previous: Option<Images<Box<[u64]>>>,
    schedule: impl FnOnce(&mut [Job<'_>]),
    kernel: Kernel,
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
