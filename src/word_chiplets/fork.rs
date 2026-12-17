//! Independently seeded chiplet IOP transcripts, bound back to one parent.
//!
//! The parent must already bind the base commitment/OOD, public program/layout
//! and any gamma-dependent commitments required by these jobs. This module
//! checks the ordered public role/count directory, samples a distinct256-bit
//! seed per job, runs each child IOP, then binds EVERY child proof digest before
//! returning. Only afterwards may the caller sample global batching weights
//! and authenticate the returned word functionals to the parent commitment.
//!
//! The pinned native kernel pool has one dispatch mutex and forbids nested
//! dispatch. Parallel children therefore use bounded scoped driver threads,
//! OUTSIDE that pool. They share its workers; inner kernel dispatches serialize,
//! while independent non-pool sections may overlap. No per-child pool is made.
//! Sequential and parallel modes use exactly the same transcript schedule and
//! proof format. Scheduling is a prover-only choice, absent from verification.
use crate::{Digest, E, Error, ErrorPath, ErrorType, Result};
use std::collections::BTreeSet;

pub const MAX_JOBS: usize = 64;
const JOBS_LABEL: &[u8] = b"ZoltraaK.experimental.chiplet-fork.jobs.v1";
const CHILD_IV_LABEL: &[u8] = b"ZoltraaK.experimental.chiplet-fork.child-transcript.v1";
const CHILD_INPUT_LABEL: &[u8] = b"ZoltraaK.experimental.chiplet-fork.child-input.v1";
const PROOF_LABEL: &[u8] = b"ZoltraaK.experimental.chiplet-fork.proof.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub role: u64,
    pub count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Execution {
    Sequential,
    /// Budget includes the existing shared pool's workers and child drivers.
    /// The effective driver count is capped by jobs and the available budget.
    Parallel {
        max_children: usize,
        total_threads: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildProof<C> {
    pub proof: Vec<u8>,
    /// Must be encoded in or deterministically derived from the child IOP.
    /// A callback's unbound side result is not authenticated by this helper.
    pub claim: C,
}

#[derive(Clone, Copy, Debug)]
struct ChildContext {
    public_input: Digest,
}

fn invalid(detail: &'static str) -> Error {
    Error::new(ErrorPath::Description, ErrorType::MustNotHappen, detail)
}

fn rejected(detail: &'static str) -> Error {
    Error::new(ErrorPath::Verification, ErrorType::ProofRejected, detail)
}

fn directory_digest(jobs: &[Job]) -> Result<Digest> {
    if jobs.len() > MAX_JOBS {
        return Err(invalid("too many public chiplet fork roles"));
    }
    let mut seen = BTreeSet::new();
    let mut hash = keccak256::Hasher::new();
    hash.update(JOBS_LABEL)
        .update(&(jobs.len() as u64).to_le_bytes());
    for job in jobs {
        if !seen.insert(job.role) {
            return Err(invalid("chiplet fork roles must be unique"));
        }
        hash.update(&job.role.to_le_bytes())
            .update(&job.count.to_le_bytes());
    }
    Ok(Digest(hash.finalize()))
}

fn child_iv() -> Digest {
    Digest(keccak256::hash(CHILD_IV_LABEL))
}

fn child_context(directory: Digest, index: usize, job: Job, seed: Digest) -> ChildContext {
    let mut hash = keccak256::Hasher::new();
    hash.update(CHILD_INPUT_LABEL)
        .update(&directory.0)
        .update(&(index as u64).to_le_bytes())
        .update(&job.role.to_le_bytes())
        .update(&job.count.to_le_bytes())
        .update(&seed.0);
    ChildContext {
        public_input: Digest(hash.finalize()),
    }
}

fn proof_digest(context: ChildContext, proof: &[u8]) -> Digest {
    let mut hash = keccak256::Hasher::new();
    hash.update(PROOF_LABEL)
        .update(&context.public_input.0)
        .update(&(proof.len() as u64).to_le_bytes())
        .update(proof);
    Digest(hash.finalize())
}

fn next_root(t: &mut leanvm_verifier::transcript::Transcript<'_>) -> Result<Digest> {
    Ok(Digest::from_halves(t.next_scalar()?, t.next_scalar()?))
}

fn unique_seed(mut sample: impl FnMut() -> E, previous: &mut BTreeSet<[u8; 32]>) -> Digest {
    loop {
        let seed = Digest::from_halves(sample(), sample());
        if previous.insert(seed.0) {
            return seed;
        }
    }
}

/// Verify every child and its exhaustion, then bind/check the ordered child
/// digests on the parent. Callers must derive `jobs` from authenticated public
/// state and verify callbacks must return only checked word-claim obligations.
pub fn verify_and_bind<C, P: AsRef<[u8]>>(
    parent: &mut leanvm_verifier::transcript::Transcript<'_>,
    jobs: &[Job],
    proofs: &[P],
    mut callback: impl FnMut(usize, &mut leanvm_verifier::transcript::Transcript<'_>) -> Result<C>,
) -> Result<Vec<C>> {
    let directory = directory_digest(jobs)?;
    if proofs.len() != jobs.len() {
        return Err(rejected("chiplet fork proof count mismatch"));
    }
    if next_root(parent)? != directory {
        return Err(rejected(
            "chiplet fork public role/count directory mismatch",
        ));
    }
    let mut seeds = BTreeSet::new();
    let contexts: Vec<_> = jobs
        .iter()
        .enumerate()
        .map(|(index, &job)| {
            let seed = unique_seed(|| parent.sample(), &mut seeds);
            child_context(directory, index, job, seed)
        })
        .collect();
    let iv = child_iv();
    let mut claims = Vec::with_capacity(jobs.len());
    for (index, (context, proof)) in contexts.iter().zip(proofs).enumerate() {
        let mut child = leanvm_verifier::transcript::Transcript::new(
            proof.as_ref(),
            iv,
            context.public_input,
            true,
        );
        let claim = callback(index, &mut child)?;
        child.finish()?;
        claims.push(claim);
    }
    // No parent batching challenge is sampled until every child proof is fixed.
    for (context, proof) in contexts.into_iter().zip(proofs) {
        if next_root(parent)? != proof_digest(context, proof.as_ref()) {
            return Err(rejected("chiplet fork proof digest mismatch"));
        }
    }
    Ok(claims)
}

#[cfg(feature = "prover")]
impl Execution {
    /// Report the actual scheduling width; a full kernel pool can leave only
    /// one driver under a strict total thread budget. This does not alter IOP.
    pub fn driver_count(self, jobs: usize) -> Result<usize> {
        if jobs == 0 {
            return Ok(0);
        }
        match self {
            Self::Sequential => Ok(1),
            Self::Parallel {
                max_children,
                total_threads,
            } => {
                let available = std::thread::available_parallelism().map_or(1, |n| n.get());
                let kernels = parallel::num_threads();
                if max_children == 0 || total_threads < kernels || total_threads > available {
                    return Err(invalid(
                        "chiplet fork thread budget does not cover the shared kernel pool",
                    ));
                }
                Ok(jobs
                    .min(max_children)
                    .min(total_threads - kernels.saturating_sub(1)))
            }
        }
    }
}

/// Run the child IOPs with independently sampled streams, then bind their
/// digests to the parent. The callbacks must not spawn detached work. Parallel
/// mode must be called outside any native pool task; a zero-item dispatch
/// checks that restriction before any driver thread can be created.
#[cfg(feature = "prover")]
pub fn prove_and_bind<C: Send>(
    parent: &mut primitives::transcript::ProverState,
    jobs: &[Job],
    execution: Execution,
    callback: impl Fn(usize, &mut primitives::transcript::ProverState) -> Result<C> + Sync,
) -> Result<Vec<ChildProof<C>>> {
    let directory = directory_digest(jobs)?;
    let drivers = execution.driver_count(jobs.len())?;
    if drivers > 1 {
        // The pool exposes no in-task query. Its documented zero-work dispatch
        // still checks the no-nesting invariant, without launching a kernel.
        parallel::for_each_chunk(0, |_, _| {});
    }
    parent.add_root(&directory.0);
    let mut seeds = BTreeSet::new();
    let contexts: Vec<_> = jobs
        .iter()
        .enumerate()
        .map(|(index, &job)| {
            let seed = unique_seed(
                || {
                    let [a, b] = parent.sample().to_limbs();
                    E::new(a, b)
                },
                &mut seeds,
            );
            child_context(directory, index, job, seed)
        })
        .collect();
    let run = |index: usize| -> Result<ChildProof<C>> {
        let mut child = primitives::transcript::ProverState::new(
            child_iv().words(),
            contexts[index].public_input.words(),
        );
        let claim = callback(index, &mut child)?;
        Ok(ChildProof {
            proof: child.into_proof(),
            claim,
        })
    };
    let output = if drivers <= 1 {
        (0..jobs.len()).map(run).collect::<Result<Vec<_>>>()?
    } else {
        use std::sync::{
            Mutex,
            atomic::{AtomicUsize, Ordering},
        };
        let next = AtomicUsize::new(0);
        let output: Vec<_> = (0..jobs.len()).map(|_| Mutex::new(None)).collect();
        std::thread::scope(|scope| -> Result<()> {
            let mut handles = Vec::with_capacity(drivers);
            let mut failed = false;
            for driver in 0..drivers {
                let run = &run;
                let next = &next;
                let output = &output;
                let handle = std::thread::Builder::new()
                    .name(format!("chiplet-fork-{driver}"))
                    .spawn_scoped(scope, move || {
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            if index >= output.len() {
                                break;
                            }
                            let result = run(index);
                            *output[index].lock().unwrap() = Some(result);
                        }
                    });
                match handle {
                    Ok(handle) => handles.push(handle),
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            // Join every driver even after a spawn or callback panic. No work
            // outlives this call and no child holds a parent transcript borrow.
            for handle in handles {
                if handle.join().is_err() {
                    failed = true;
                }
            }
            if failed {
                Err(invalid("chiplet fork driver failed"))
            } else {
                Ok(())
            }
        })?;
        output
            .into_iter()
            .map(|value| {
                value
                    .into_inner()
                    .map_err(|_| invalid("chiplet fork result lock poisoned"))?
                    .ok_or_else(|| invalid("chiplet fork result missing"))?
            })
            .collect::<Result<Vec<_>>>()?
    };
    for (context, child) in contexts.into_iter().zip(&output) {
        parent.add_root(&proof_digest(context, &child.proof).0);
    }
    Ok(output)
}

#[cfg(all(test, feature = "prover"))]
mod tests {
    use super::*;
    use primitives::{field::F128, transcript::ProverState};

    fn public() -> (Digest, Digest) {
        (
            Digest(keccak256::hash(b"fork-contract-check")),
            Digest(keccak256::hash(b"fixed-parent-context")),
        )
    }

    fn jobs() -> [Job; 3] {
        [
            Job { role: 11, count: 3 },
            Job { role: 23, count: 5 },
            Job { role: 37, count: 7 },
        ]
    }

    fn child_value(index: usize, child: &mut ProverState) -> Result<E> {
        // Exercise the real shared kernel pool from independent scoped drivers.
        // These dispatches must serialize safely, without nesting or deadlock.
        let values = parallel::map_collect(257 + index, |i| i as u64 + 1);
        let sum: u64 = values.iter().sum();
        let r = child.sample();
        let value = r.square() + F128::new(sum, index as u64);
        child.add_scalar(value);
        Ok(E::new(value.c0, value.c1))
    }

    fn read_value(
        index: usize,
        child: &mut leanvm_verifier::transcript::Transcript<'_>,
    ) -> Result<E> {
        let count = 257 + index as u64;
        let sum = count * (count + 1) / 2;
        let r = child.sample();
        let value = child.next_scalar()?;
        if value != r.square() + E::new(sum, index as u64) {
            return Err(rejected("fork check child relation"));
        }
        Ok(value)
    }

    fn make(execution: Execution) -> (Vec<u8>, Vec<Vec<u8>>, Vec<E>) {
        let (iv, public) = public();
        let mut parent = ProverState::new(iv.words(), public.words());
        let drivers = execution.driver_count(jobs().len()).unwrap();
        let barrier = std::sync::Barrier::new(drivers);
        let output = prove_and_bind(&mut parent, &jobs(), execution, |index, child| {
            // Force the first wave of drivers to overlap before any kernel
            // dispatch. A single driver cannot masquerade as concurrent here.
            if index < drivers {
                barrier.wait();
            }
            child_value(index, child)
        })
        .unwrap();
        eprintln!(
            "fork check: drivers={drivers}, kernel_threads={}",
            parallel::num_threads()
        );
        let batch = parent.sample();
        parent.add_scalar(batch);
        (
            parent.into_proof(),
            output.iter().map(|child| child.proof.clone()).collect(),
            output.into_iter().map(|child| child.claim).collect(),
        )
    }

    fn check(parent: &[u8], children: &[Vec<u8>], jobs: &[Job]) -> Result<Vec<E>> {
        let (iv, public) = public();
        let mut transcript = leanvm_verifier::transcript::Transcript::new(parent, iv, public, true);
        let claims = verify_and_bind(&mut transcript, jobs, children, read_value)?;
        let batch = transcript.sample();
        if transcript.next_scalar()? != batch {
            return Err(rejected("fork check parent batch"));
        }
        transcript.finish()?;
        Ok(claims)
    }

    #[test]
    fn sequential_and_concurrent_forks_have_identical_binding_and_proof_format() {
        let sequential = make(Execution::Sequential);
        let concurrent = make(Execution::Parallel {
            max_children: 3,
            total_threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        });
        assert_eq!(sequential, concurrent);
        assert_eq!(
            check(&sequential.0, &sequential.1, &jobs()).unwrap(),
            sequential.2
        );
    }

    #[test]
    fn public_roles_counts_order_digests_and_child_exhaustion_are_all_checked() {
        let (parent, children, _) = make(Execution::Sequential);
        let mut wrong_jobs = jobs();
        wrong_jobs[0].count ^= 1;
        assert!(check(&parent, &children, &wrong_jobs).is_err());
        wrong_jobs = jobs();
        wrong_jobs[0].role ^= 1;
        assert!(check(&parent, &children, &wrong_jobs).is_err());
        let mut swapped = children.clone();
        swapped.swap(0, 1);
        assert!(check(&parent, &swapped, &jobs()).is_err());
        let mut trailing = children.clone();
        trailing[0].push(0);
        assert!(check(&parent, &trailing, &jobs()).is_err());
        let mut missing = children.clone();
        missing.pop();
        assert!(check(&parent, &missing, &jobs()).is_err());
        let mut altered_parent = parent;
        altered_parent[32] ^= 1;
        assert!(check(&altered_parent, &children, &jobs()).is_err());
    }
}
