//! Static assignment of WG2 instances. Each row is indexed by worker ID.
use crate::allocation::{AllocationPlan, Batch, Buffers};
use crate::discovery::Instance;
use std::ops::{Index, IndexMut};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentCount {
    pub id: usize,
    pub count: usize,
}

/// Called once before execution. Fill each row with nonnegative counts summing to its component count.
pub trait Scheduler {
    fn distribute(
        &self,
        components: &[ComponentCount],
        threads: usize,
        distribution: &mut Distribution,
    );
}

pub struct Distribution {
    threads: usize,
    cells: Box<[usize]>,
}

impl Index<usize> for Distribution {
    type Output = [usize];
    fn index(&self, id: usize) -> &[usize] {
        &self.cells[id * self.threads..][..self.threads]
    }
}

impl IndexMut<usize> for Distribution {
    fn index_mut(&mut self, id: usize) -> &mut [usize] {
        &mut self.cells[id * self.threads..][..self.threads]
    }
}

pub struct BalancedStaticScheduler;

impl Scheduler for BalancedStaticScheduler {
    fn distribute(
        &self,
        components: &[ComponentCount],
        threads: usize,
        distribution: &mut Distribution,
    ) {
        let mut first = 0;
        for &ComponentCount { id, count } in components {
            let row = &mut distribution[id];
            row.fill(count / threads);
            // Carry the remainder around the same ring across component boundaries.
            for _ in 0..count % threads {
                row[first] += 1;
                first = (first + 1) % threads;
            }
        }
    }
}

impl Distribution {
    pub fn new<const C: usize>(
        plan: &AllocationPlan<C>,
        threads: usize,
        scheduler: &impl Scheduler,
    ) -> Self {
        assert!(threads > 0, "WG2 needs at least one worker");
        let components: [_; C] = std::array::from_fn(|id| ComponentCount {
            id,
            count: plan.components()[id].count,
        });
        let mut result = Self {
            threads,
            cells: vec![0; C.checked_mul(threads).expect("distribution size overflow")]
                .into_boxed_slice(),
        };
        scheduler.distribute(&components, threads, &mut result);
        assert_eq!(result.threads, threads, "scheduler changed worker count");
        assert_eq!(
            result.cells.len(),
            C * threads,
            "scheduler changed component count"
        );
        for ComponentCount { id, count } in components {
            let assigned = result[id].iter().try_fold(0usize, |n, &k| n.checked_add(k));
            assert_eq!(
                assigned,
                Some(count),
                "invalid distribution for component {id}"
            );
        }
        result
    }
}

struct Work<'a, R: ?Sized> {
    records: &'a R,
    chunks: Vec<Batch<'a>>,
}

enum Command<R: ?Sized + 'static> {
    Starting,
    Waiting,
    Run(Work<'static, R>),
    Stop,
}

struct Signal<R: ?Sized + Sync + 'static> {
    command: Mutex<Command<R>>,
    changed: Condvar,
}

struct Worker<R: ?Sized + Sync + 'static> {
    signal: Arc<Signal<R>>,
    handle: Option<JoinHandle<()>>,
}

impl<R: ?Sized + Sync + 'static> Worker<R> {
    fn start(write: impl for<'a> Fn(&R, Batch<'a>) + Send + 'static, stack: usize) -> Self {
        let signal = Arc::new(Signal {
            command: Mutex::new(Command::Starting),
            changed: Condvar::new(),
        });
        let shared = signal.clone();
        let run = move || {
            let mut command = shared.command.lock().unwrap();
            *command = Command::Waiting;
            shared.changed.notify_one();
            let mut command = shared
                .changed
                .wait_while(command, |c| matches!(c, Command::Waiting))
                .unwrap();
            let job = std::mem::replace(&mut *command, Command::Stop);
            drop(command);
            if let Command::Run(work) = job {
                for chunk in work.chunks {
                    write(work.records, chunk);
                }
            }
        };
        let handle = thread::Builder::new()
            .stack_size(stack)
            .spawn(run)
            .expect("start WG2 worker");
        let command = signal.command.lock().unwrap();
        drop(
            signal
                .changed
                .wait_while(command, |c| matches!(c, Command::Starting))
                .unwrap(),
        );
        Self {
            signal,
            handle: Some(handle),
        }
    }

    fn submit(&self, work: Work<'static, R>) {
        *self.signal.command.lock().unwrap() = Command::Run(work);
        self.signal.changed.notify_one();
    }

    fn join(&mut self) -> thread::Result<()> {
        if let Some(handle) = self.handle.take() {
            // Never abandon a submitted borrow, including during unwinding.
            let mut command = self
                .signal
                .command
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if matches!(*command, Command::Waiting) {
                *command = Command::Stop;
                self.signal.changed.notify_one();
            }
            drop(command);
            handle.join()
        } else {
            Ok(())
        }
    }
}

impl<R: ?Sized + Sync + 'static> Drop for Worker<R> {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

/// Single-use team. Worker zero runs on the calling thread. Other threads
/// wait for one handoff and then execute their lists without further locks.
pub struct Workers<R: ?Sized + Sync + 'static = [Instance]> {
    // Nonempty assignments in component order, with the worker and chunk size fixed.
    assignments: Box<[(usize, usize)]>,
    workers: Vec<Worker<R>>,
    // Empty until run borrows the final buffers. Capacities are fixed in preparation.
    lists: Vec<Vec<Batch<'static>>>,
}

impl<R: ?Sized + Sync + 'static> Workers<R> {
    pub fn prepare<const C: usize>(
        plan: &AllocationPlan<C>,
        threads: usize,
        scheduler: &impl Scheduler,
        write: impl for<'a> Fn(&R, Batch<'a>) + Send + Copy + 'static,
    ) -> Self {
        let distribution = Distribution::new(plan, threads, scheduler);
        if threads == 1 {
            return Self {
                assignments: Box::default(),
                workers: Vec::new(),
                lists: Vec::new(),
            };
        }
        let mut sizes = vec![0; threads];
        let mut assignments = Vec::new();
        for id in 0..C {
            for (worker, &count) in distribution[id].iter().enumerate() {
                if count != 0 {
                    sizes[worker] += 1;
                    assignments.push((worker, count));
                }
            }
        }
        let lists = sizes.into_iter().map(Vec::with_capacity).collect();
        // Generated row writers use large stack frames before optimization.
        // The Osaka block has a writer above 8 MiB, plus the dispatch frame.
        // A parent thread's stack reservation does not propagate to workers.
        let stack = std::env::var("RUST_MIN_STACK")
            .ok()
            .and_then(|bytes| bytes.parse::<usize>().ok())
            .unwrap_or(0)
            .max(16 << 20);
        let workers = (1..threads).map(|_| Worker::start(write, stack)).collect();
        Self {
            assignments: assignments.into_boxed_slice(),
            workers,
            lists,
        }
    }

    pub fn run<'a, const C: usize>(
        self,
        plan: &'a AllocationPlan<C>,
        buffers: &'a mut Buffers,
        records: &'a R,
        write: impl for<'b> Fn(&R, Batch<'b>),
    ) {
        let batches = plan.batches(buffers);
        let Self {
            assignments,
            mut workers,
            lists,
        } = self;
        if workers.is_empty() {
            for batch in batches {
                write(records, batch);
            }
            return;
        }
        let mut assignments = assignments.iter();
        let mut lists: Vec<Vec<Batch<'a>>> = lists;
        for batch in batches {
            let mut rest = batch;
            // Bind the precomputed partitions only while the caller's buffers
            // are borrowed. No scheduler calls or new allocations here.
            while !rest.indices.is_empty() {
                let &(worker, len) = assignments.next().unwrap();
                let (chunk, tail) = rest.split_at(len);
                lists[worker].push(chunk);
                rest = tail;
            }
        }
        assert!(assignments.next().is_none());
        let mut lists = lists.into_iter();
        let local = lists.next().unwrap();
        for (worker, chunks) in workers.iter_mut().zip(lists) {
            let work = Work { records, chunks };
            // SAFETY: these disjoint reborrows are sent only inside run. No handle
            // escapes: all workers join before run returns, including on unwind
            // via Worker::drop. The callback is valid for arbitrary lifetimes.
            let work = unsafe { std::mem::transmute::<Work<'a, R>, Work<'static, R>>(work) };
            worker.submit(work);
        }
        for chunk in local {
            write(records, chunk);
        }
        for worker in &mut workers {
            if let Err(payload) = worker.join() {
                std::panic::resume_unwind(payload);
            }
        }
    }
}
