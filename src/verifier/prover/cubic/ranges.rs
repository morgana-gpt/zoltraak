//! Prover-only scheduling in the original row order. No row is split.
use std::ops::Range;

const JOBS_PER_WORKER: usize = 4;
const BIND_GRAIN: usize = 16;

/// Small row vectors retain their existing guided scheduling. In particular,
/// this avoids coarsening bus rows that already have short queue claims.
pub(super) fn plan(
    rows: usize,
    workers: usize,
    weight: impl Fn(usize) -> usize,
) -> Option<Vec<Range<usize>>> {
    let budget = workers.saturating_mul(JOBS_PER_WORKER).max(1);
    if workers <= 1 || rows <= budget.saturating_mul(BIND_GRAIN) {
        return None;
    }
    Some(partition(rows, budget, weight))
}

fn partition(rows: usize, budget: usize, weight: impl Fn(usize) -> usize) -> Vec<Range<usize>> {
    if rows == 0 {
        return vec![];
    }
    let jobs = budget.max(1).min(rows);
    // There are at most usize::MAX rows, each with at most usize::MAX work.
    // Their sum fits u128 on the supported 32/64-bit targets. Prefix targets
    // use quotient/remainder, so total * jobs need never be formed.
    let total: u128 = (0..rows).map(|i| weight(i).max(1) as u128).sum();
    let quotient = total / jobs as u128;
    let remainder = total % jobs as u128;
    let target = |j: usize| quotient * j as u128 + (j as u128).min(remainder);
    let mut ranges = Vec::with_capacity(jobs);
    let (mut start, mut prefix, mut next) = (0, 0u128, 1);
    for i in 0..rows {
        prefix += weight(i).max(1) as u128;
        if i + 1 < rows && next < jobs && prefix >= target(next) {
            ranges.push(start..i + 1);
            start = i + 1;
            // An indivisible heavy row may cross several targets. Skip those
            // targets rather than creating empty ranges or splitting the row.
            while next < jobs && prefix >= target(next) {
                next += 1;
            }
        }
    }
    ranges.push(start..rows);
    ranges
}

/// Each mutable slice is disjoint and remains in its original position.
pub(super) fn for_each_mut<T: Send>(
    rows: &mut [T],
    ranges: &[Range<usize>],
    run: impl Fn(&mut [T]) + Sync,
) {
    let mut jobs = Vec::with_capacity(ranges.len());
    let mut tail = rows;
    let mut end = 0;
    for range in ranges {
        debug_assert_eq!(range.start, end);
        debug_assert!(!range.is_empty());
        let (job, rest) = tail.split_at_mut(range.len());
        jobs.push(job);
        tail = rest;
        end = range.end;
    }
    debug_assert!(tail.is_empty());
    parallel::chunks_mut(&mut jobs, 1, |_, jobs| {
        for job in jobs {
            run(job);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partitions_cover_order_and_bound_indivisible_work() {
        let cases = [
            vec![],
            vec![0],
            vec![1],
            vec![0; 257],
            vec![1; 257],
            vec![1, 1, usize::MAX, 1, 1],
            vec![usize::MAX; 200],
            (0..257).collect(),
            (0..400)
                .map(|i| if i % 2 == 0 { 1 } else { 1 << 20 })
                .collect(),
        ];
        for weights in cases {
            for budget in [0, 1, 2, 4, 96, 1024] {
                let ranges = partition(weights.len(), budget, |i| weights[i]);
                let visited: Vec<_> = ranges.iter().flat_map(|range| range.clone()).collect();
                assert_eq!(visited, (0..weights.len()).collect::<Vec<_>>());
                assert!(ranges.iter().all(|range| !range.is_empty()));
                if weights.is_empty() {
                    assert!(ranges.is_empty());
                    continue;
                }
                let jobs = budget.max(1).min(weights.len());
                assert!(ranges.len() <= jobs);
                let total: u128 = weights.iter().map(|&w| w.max(1) as u128).sum();
                let maximum = weights.iter().copied().max().unwrap().max(1) as u128;
                for range in ranges {
                    let work: u128 = weights[range].iter().map(|&w| w.max(1) as u128).sum();
                    assert!(work <= total.div_ceil(jobs as u128) + maximum - 1);
                }
            }
        }
    }

    #[test]
    fn fast_path_and_safe_mutable_ranges_preserve_every_position() {
        for workers in [0usize, 1, 2, 24] {
            let cutoff = workers.saturating_mul(4).max(1).saturating_mul(16);
            assert!(plan(0, workers, |_| 0).is_none());
            assert!(plan(cutoff, workers, |_| 1).is_none());
            if workers > 1 {
                assert!(plan(cutoff + 1, workers, |_| 1).is_some());
            }
        }
        let mut rows: Vec<_> = (0..4096).collect();
        let ranges = plan(rows.len(), 24, |i| if i % 29 == 0 { 1000 } else { 1 }).unwrap();
        for_each_mut(&mut rows, &ranges, |slice| {
            for value in slice {
                *value = 3 * *value + 1;
            }
        });
        assert_eq!(rows, (0..4096).map(|i| 3 * i + 1).collect::<Vec<_>>());
        assert!(plan(usize::MAX, 1, |_| unreachable!()).is_none());
        assert!(plan(1, usize::MAX, |_| unreachable!()).is_none());
    }
}
