//! Contiguous records for independent batches of synchronous roots. Each
//! producer appends directly to one stream per component in discovery order.
use super::*;
use crate::discovery::RecordSink;
use std::ops::Range;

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
        self.streams[component].append(inputs, advice);
    }
}

/// One ordered producer with only the streams it actually emitted.
/// Its component lookup lives on the worker for the duration of discovery.
#[derive(Default)]
pub struct SparseRecords<const C: usize> {
    streams: Vec<(usize, Stream)>,
}

struct SparseSink<'a, const C: usize> {
    slots: [usize; C],
    records: &'a mut SparseRecords<C>,
}

impl<const C: usize> SparseRecords<C> {
    pub fn sink(&mut self) -> impl RecordSink + '_ {
        let mut slots = [usize::MAX; C];
        for (slot, (id, _)) in self.streams.iter().enumerate() {
            slots[*id] = slot;
        }
        SparseSink {
            slots,
            records: self,
        }
    }
}

impl<const C: usize> RecordSink for SparseSink<'_, C> {
    #[inline]
    fn record(&mut self, component: usize, inputs: &[u64], advice: &[u64]) {
        let slot = &mut self.slots[component];
        let streams = &mut self.records.streams;
        if *slot == usize::MAX {
            *slot = streams.len();
            streams.push((component, Stream::default()));
        }
        streams[*slot].1.append(inputs, advice);
    }
}

impl Stream {
    #[inline]
    fn append(&mut self, inputs: &[u64], advice: &[u64]) {
        let stride = inputs.len() + advice.len();
        if self.count == 0 {
            self.inputs = inputs.len();
            self.stride = stride;
        } else {
            assert_eq!(
                (self.inputs, self.stride),
                (inputs.len(), stride),
                "record shape changed"
            );
        }
        self.count = self.count.checked_add(1).expect("record count overflow");
        self.words.extend_from_slice(inputs);
        self.words.extend_from_slice(advice);
    }

    pub fn rows(&self) -> impl Iterator<Item = (&[u64], &[u64])> {
        self.rows_in(0..self.count)
    }

    pub fn rows_in(&self, rows: Range<usize>) -> impl Iterator<Item = (&[u64], &[u64])> {
        assert!(rows.start <= rows.end && rows.end <= self.count);
        // Zero-word components also have a meaningful invocation count.
        rows.map(move |i| {
            let start = i * self.stride;
            self.words[start..start + self.stride].split_at(self.inputs)
        })
    }
}

type Kernel<S> = fn(&S, usize, &Stream, Destinations<'_>);
type ChunkKernel<S> = fn(&S, usize, &Stream, Range<usize>, Destinations<'_>);

enum Writer<S> {
    Whole(Kernel<S>),
    Chunked(ChunkKernel<S>),
}

impl<S> Writer<S> {
    fn batch_rows(&self, stride: Layout) -> usize {
        if matches!(self, Self::Whole(_)) {
            return usize::MAX;
        }
        // Target one MiB across all nine images. Bound narrow and zero-word
        // streams by row count too. A single wide row is never split.
        let words = stride
            .boolean
            .saturating_add(stride.field)
            .saturating_mul(3)
            .saturating_add(stride.witness)
            .saturating_add(stride.permutation[0])
            .saturating_add(stride.permutation[1]);
        ((1 << 17) / words.max(1)).clamp(1, 1024)
    }
}

/// The end offsets are exclusive. Splitting by component rows lets one job
/// cover many small producers without moving their inputs or advice.
struct Column<'a> {
    stride: Layout,
    count: usize,
    parts: Vec<(usize, &'a Stream)>,
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Single(&'a Stream),
    Column(&'a Column<'a>),
}

impl Source<'_> {
    fn count(self) -> usize {
        match self {
            Self::Single(s) => s.count,
            Self::Column(c) => c.count,
        }
    }
}

impl Column<'_> {
    fn write<S>(
        &self,
        state: &S,
        id: usize,
        mut rows: Range<usize>,
        mut dst: Destinations<'_>,
        kernel: ChunkKernel<S>,
    ) {
        let first = self.parts.partition_point(|&(end, _)| end <= rows.start);
        for &(end, stream) in &self.parts[first..] {
            let base = end - stream.count;
            let start = rows.start - base;
            if rows.end <= end {
                kernel(state, id, stream, start..rows.end - base, dst);
                return;
            }
            // Only split at producer boundaries inside the current job.
            let size = Layout::ZERO.advance(self.stride, end - rows.start);
            kernel(state, id, stream, start..stream.count, dst.take(size));
            rows.start = end;
        }
        unreachable!("incomplete WG2 column")
    }
}

/// One disjoint output slice. The application may run jobs in any order.
pub struct Job<'a, S = ()> {
    state: &'a S,
    id: usize,
    records: Source<'a>,
    destinations: Option<Destinations<'a>>,
    rows: Range<usize>,
    write: &'a Writer<S>,
    complete: bool,
}

impl<S> Job<'_, S> {
    pub fn run(&mut self) {
        let dst = self.destinations.take().expect("WG2 job already started");
        match (self.write, self.records) {
            (Writer::Whole(write), Source::Single(stream)) => {
                write(self.state, self.id, stream, dst)
            }
            (Writer::Chunked(write), Source::Single(stream)) => {
                write(self.state, self.id, stream, self.rows.clone(), dst)
            }
            (Writer::Chunked(write), Source::Column(column)) => {
                column.write(self.state, self.id, self.rows.clone(), dst, *write)
            }
            (Writer::Whole(_), Source::Column(_)) => {
                unreachable!("whole streams cannot span producers")
            }
        }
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
    write_inner(
        state,
        layouts,
        |id| {
            groups
                .iter()
                .map(move |group| Source::Single(&group.streams[id]))
        },
        previous,
        schedule,
        Writer::Whole(kernel),
    )
}

/// Give generated writers disjoint row ranges even for one large producer.
pub fn write_chunks<const C: usize, S>(
    state: &S,
    layouts: &[Layout; C],
    groups: &[Records<C>],
    previous: Option<Images<Box<[u64]>>>,
    schedule: impl FnOnce(&mut [Job<'_, S>]),
    kernel: ChunkKernel<S>,
) -> ([ComponentRange; C], Buffers) {
    write_inner(
        state,
        layouts,
        |id| {
            groups
                .iter()
                .map(move |group| Source::Single(&group.streams[id]))
        },
        previous,
        schedule,
        Writer::Chunked(kernel),
    )
}

pub enum Groups<'a, const C: usize> {
    Dense(&'a [Records<C>]),
    Sparse(&'a [SparseRecords<C>]),
}

/// Use the same row partitioning and destination checks for both storage layouts.
pub fn write_group_chunks<const C: usize, S>(
    state: &S,
    layouts: &[Layout; C],
    groups: Groups<'_, C>,
    previous: Option<Images<Box<[u64]>>>,
    schedule: impl FnOnce(&mut [Job<'_, S>]),
    kernel: ChunkKernel<S>,
) -> ([ComponentRange; C], Buffers) {
    match groups {
        Groups::Dense(groups) => write_chunks(state, layouts, groups, previous, schedule, kernel),
        Groups::Sparse(groups) => {
            // Transpose references only. Appending in producer order preserves
            // the exact order of each component, even across empty groups.
            let mut columns: Vec<_> = layouts
                .iter()
                .map(|&stride| Column {
                    stride,
                    count: 0,
                    parts: Vec::new(),
                })
                .collect();
            for group in groups {
                for (id, stream) in &group.streams {
                    let column = &mut columns[*id];
                    column.count = column
                        .count
                        .checked_add(stream.count)
                        .expect("record count overflow");
                    column.parts.push((column.count, stream));
                }
            }
            write_inner(
                state,
                layouts,
                |id| {
                    std::iter::once(match columns[id].parts.as_slice() {
                        [(_, stream)] => Source::Single(stream),
                        _ => Source::Column(&columns[id]),
                    })
                },
                previous,
                schedule,
                Writer::Chunked(kernel),
            )
        }
    }
}

fn write_inner<'a, const C: usize, S, I: Iterator<Item = Source<'a>>>(
    state: &S,
    layouts: &[Layout; C],
    streams: impl Fn(usize) -> I,
    previous: Option<Images<Box<[u64]>>>,
    schedule: impl FnOnce(&mut [Job<'_, S>]),
    writer: Writer<S>,
) -> ([ComponentRange; C], Buffers) {
    let mut job_count = 0usize;
    let counts = array::from_fn(|i| {
        let batch = writer.batch_rows(layouts[i]);
        streams(i)
            .try_fold(0usize, |n, stream| {
                let rows = stream.count();
                job_count = job_count.checked_add(rows.div_ceil(batch))?;
                n.checked_add(rows)
            })
            .expect("record or job count overflow")
    });
    let (components, total) = ranges(layouts, counts);
    let mut buffers = Buffers::new(total, previous);
    let mut dst = buffers.borrow();
    let mut jobs = Vec::with_capacity(job_count);
    for (id, &stride) in layouts.iter().enumerate() {
        let batch = writer.batch_rows(stride);
        for records in streams(id) {
            let count = records.count();
            let mut first = 0;
            while first < count {
                let len = batch.min(count - first);
                let size = Layout::ZERO.advance(stride, len);
                jobs.push(Job {
                    state,
                    id,
                    records,
                    destinations: Some(dst.take(size)),
                    rows: first..first + len,
                    write: &writer,
                    complete: false,
                });
                first += len;
            }
        }
    }
    debug_assert_eq!(jobs.len(), job_count);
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
    fn sparse_jobs_cross_producer_boundaries_in_component_order() {
        fn render(groups: Groups<'_, 2>) -> (usize, Vec<u64>, [ComponentRange; 2]) {
            let seen = std::cell::RefCell::new(Vec::new());
            let mut jobs_seen = 0;
            let (components, _) = write_group_chunks(
                &seen,
                &[
                    Layout {
                        witness: 1,
                        permutation: [0, 1],
                        ..Layout::ZERO
                    },
                    Layout::ZERO,
                ],
                groups,
                None,
                |jobs| {
                    jobs_seen = jobs.len();
                    jobs.iter_mut().rev().for_each(Job::run);
                },
                |seen, id, records, rows, mut dst| {
                    for (inputs, advice) in records.rows_in(rows) {
                        if id == 0 {
                            seen.borrow_mut().push(inputs[0]);
                            take_words::<1>(&mut dst.witness)[0].write(inputs[0]);
                            take_words::<1>(&mut dst.permutation[1])[0].write(advice[0]);
                        } else {
                            assert!(inputs.is_empty() && advice.is_empty());
                            seen.borrow_mut().push(u64::MAX);
                        }
                    }
                    assert!(dst.is_empty());
                },
            );
            (jobs_seen, seen.into_inner(), components)
        }

        let mut dense = Records::<2>::default();
        let mut sparse = Vec::new();
        let mut row = 0u64;
        for n in [0, 1, 1023, 2, 2047, 1, 0, 7] {
            let mut group = SparseRecords::<2>::default();
            {
                let mut sink = group.sink();
                for _ in 0..n {
                    sink.record(1, &[], &[]);
                    sink.record(0, &[row], &[row + 1]);
                    dense.record(0, &[row], &[row + 1]);
                    dense.record(1, &[], &[]);
                    row += 1;
                }
            }
            sparse.push(group);
        }
        let reference = render(Groups::Dense(&[dense]));
        assert_eq!(render(Groups::Sparse(&sparse)), reference);
    }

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
