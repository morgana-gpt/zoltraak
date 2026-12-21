use zoltraak_witness_runtime::{
    allocation::{AllocationPlan, Layout},
    discovery::Instance,
    distribution::{BalancedStaticScheduler, ComponentCount, Distribution, Scheduler, Workers},
};

fn records(counts: &[usize]) -> Vec<Instance> {
    counts
        .iter()
        .enumerate()
        .flat_map(|(component, &n)| {
            (0..n).map(move |_| Instance {
                component,
                inputs: vec![],
                advice: vec![],
            })
        })
        .collect()
}

#[test]
fn remainders_rotate_past_empty_components() {
    let records = records(&[7, 6, 0, 5, 3]);
    let plan = AllocationPlan::new(&[Layout::<0>::ZERO; 5], &records);
    let d = Distribution::new(&plan, 4, &BalancedStaticScheduler);
    assert_eq!(d[0], [2, 2, 2, 1]);
    assert_eq!(d[1], [2, 1, 1, 2]);
    assert_eq!(d[2], [0; 4]);
    assert_eq!(d[3], [1, 2, 1, 1]);
    assert_eq!(d[4], [1, 0, 1, 1]);
    for threads in 1..32 {
        let d = Distribution::new(&plan, threads, &BalancedStaticScheduler);
        let mut totals = vec![0; threads];
        for (id, r) in plan.components().iter().enumerate() {
            assert_eq!(d[id].iter().sum::<usize>(), r.count);
            for (sum, &n) in totals.iter_mut().zip(&d[id]) {
                assert!((r.count / threads..=r.count.div_ceil(threads)).contains(&n));
                *sum += n;
            }
        }
        assert!(totals.iter().max().unwrap() - totals.iter().min().unwrap() <= 1);
    }
}

struct Invalid([usize; 2]);
impl Scheduler for Invalid {
    fn distribute(&self, _: &[ComponentCount], _: usize, d: &mut Distribution) {
        d[0].copy_from_slice(&self.0);
    }
}

#[test]
fn rejects_zero_threads_incomplete_duplicate_and_overflowing_assignments() {
    let plan = AllocationPlan::new(&[Layout::<0>::ZERO], &records(&[1]));
    assert!(
        std::panic::catch_unwind(|| Distribution::new(&plan, 0, &BalancedStaticScheduler)).is_err()
    );
    for row in [[0, 0], [1, 1], [usize::MAX, 2]] {
        assert!(std::panic::catch_unwind(|| Distribution::new(&plan, 2, &Invalid(row))).is_err());
    }
}

#[test]
fn worker_and_caller_failures_join_every_sibling() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static DONE: AtomicUsize = AtomicUsize::new(0);
    let records = records(&[4]);
    let plan = AllocationPlan::new(&[Layout::<0>::ZERO], &records);
    for fail in [0, 1, 3] {
        DONE.store(0, Ordering::SeqCst);
        let write =
            move |_: &[Instance], batch: zoltraak_witness_runtime::allocation::Batch<'_, 0>| {
                if batch.indices[0] == fail {
                    panic!("deliberate writer failure");
                }
                DONE.fetch_add(1, Ordering::SeqCst);
            };
        let error = std::panic::catch_unwind(|| {
            let workers = Workers::prepare(&plan, 4, &BalancedStaticScheduler, write);
            workers.run(&plan, &mut plan.allocate(), &records, write);
        });
        assert!(error.is_err());
        assert_eq!(DONE.load(Ordering::SeqCst), 3);
    }
}
