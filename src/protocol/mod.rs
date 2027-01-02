//! Morglir tiled RCS, revision 0.2. One commitment to compact words and one
//! deferred functional of the fixed eight-channel program tensor.
//!
//! Build a [`Protocol`] once per program. [`Protocol::verify`] makes the
//! final decision. [`Protocol::verify_core`] exposes the obligation for
//! callers that accumulate it with [`Protocol::fold_children`].
//!
//! A callable Keccak-f receives 25 input and 25 expected output lanes.
//! Each call additionally commits its private 25-lane state after twelve rounds.
//! Both halves reduce through one twelve-level packed chi GKR. Their base
//! round shares challenges with ordinary Boolean and native R1CS and the
//! tuple-product frontier. The initial tiling authenticates the endpoints
//! with the other witness claim in one bit-view ringswitch and WHIR opening.
pub(crate) mod accumulation;
pub use accumulation::{FoldChild, MatrixPair};
#[cfg(feature = "bitz")]
mod bitz;
mod component;
pub use component::Component;
mod keccak;
mod key;
mod matrix;
pub use matrix::{Matrix, NaiveMatrix, ProgramMatrix};
#[cfg(feature = "prover")]
pub use primitives::field::F128;
mod program;
#[cfg(feature = "prover")]
pub(crate) mod prover;
#[cfg(feature = "prover")]
pub use prover::{FoldProfile, MatrixProfile, ProverWorkspace, Wg2, pack_frames, pack_wg2};
pub(crate) mod product;
mod quadratic;
mod rmfe;
pub(crate) mod round_matrix;
pub(crate) mod rs64;
pub use round_matrix::{KeccakMatrix, RoundMatrixClaim};
pub(crate) mod shape;
mod stats;
#[cfg(feature = "prover")]
pub use stats::{ChannelStats, LinearLayerStats, ProgramReport};
pub use stats::{ComponentStats, ExecutionStats, ProgramStats};
mod sumcheck;
mod tensor;
mod tiling;
mod vspark;
pub use vspark::VsparkMatrix;
#[cfg(feature = "prover")]
pub(crate) mod whir_trace;

use crate::{
    Digest, E, Proof, Result, Statement,
    error::require,
    transcript::{ONE, ProofTranscript, dot, eq_index, eq_kernel, grinding_bits},
};
use shape::Shape;
pub use shape::{BooleanBackend, Channel, Entry, Header, Interval, Profile, Program, Tile};
pub use tensor::{Accumulator, TemplateClaim};
use tiling::LocalPoint;
#[derive(Clone, Debug)]
pub struct ChildObligations {
    pub tensor: TemplateClaim,
    pub keccak: Vec<RoundMatrixClaim>,
}

/// A program's fixed key and the operations that use it.
///
/// Construct it once and reuse it across statements. Verification is always
/// available. With the `prover` feature, the same key also prepares and caches
/// the maps for proving. Per-execution inputs stay with the caller.
pub struct Protocol {
    matrix: Box<dyn ProgramMatrix>,
    id: Digest,
    #[cfg(feature = "prover")]
    maps: [std::sync::OnceLock<prover::PreparedMaps>; 2],
    // Only the explicit WG2-only constructor discards the direct prover's
    // entries. A regular key can have an empty tensor too.
    #[cfg(feature = "prover")]
    wg2_only: Option<stats::ChannelSummary>,
    #[cfg(feature = "prover")]
    fold_axes: std::sync::OnceLock<prover::FoldAxes>,
}
fn query(t: &mut ProofTranscript, n: usize) -> Result<Vec<E>> {
    t.grind_check(grinding_bits(n as u128))?;
    Ok(t.samples(n))
}
impl Protocol {
    /// The key producer supplies the matrix once. No evaluation path can
    /// replace it, including when evaluating a fresh (unfolded) proof.
    pub fn new(matrix: impl ProgramMatrix + 'static) -> Result<Self> {
        let program = matrix.program();
        program.validate()?;
        let id = key::identity(&matrix);
        Ok(Self {
            matrix: Box::new(matrix),
            id,
            #[cfg(feature = "prover")]
            maps: Default::default(),
            #[cfg(feature = "prover")]
            wg2_only: None,
            #[cfg(feature = "prover")]
            fold_axes: Default::default(),
        })
    }
    /// Explicit entry-based key for programs supplied as sparse tensors.
    pub fn naive(program: Program) -> Result<Self> {
        Self::new(NaiveMatrix::new(program)?)
    }
    /// The standard key for an extracted affine DSL program.
    pub fn vspark(built: &crate::dsl::build::BuiltProgram, profile: Profile) -> Result<Self> {
        Self::new(VsparkMatrix::new(built, profile, 3)?)
    }
    /// A V-SPARK key for proving exclusively from complete WG2 images.
    /// Build and validate the same matrix as [`Self::vspark`], then release
    /// the expanded entries used by the direct prover. This lowers retained
    /// memory after construction. Verification and folding are unchanged.
    #[cfg(feature = "prover")]
    pub fn vspark_wg2_only(
        built: &crate::dsl::build::BuiltProgram,
        profile: Profile,
    ) -> Result<Self> {
        let (matrix, channels) = VsparkMatrix::wg2_only(built, profile, 3)?;
        let mut key = Self::new(matrix)?;
        key.wg2_only = Some(channels);
        Ok(key)
    }
    pub fn matrix(&self) -> &dyn ProgramMatrix {
        self.matrix.as_ref()
    }
    /// Program layout. V-SPARK retains sparse entries only on keys that
    /// support direct proving. Use `lower_sparse` for an explicit key.
    pub fn program(&self) -> &Program {
        self.matrix.program()
    }
    /// Fiat–Shamir identity of this verifying key, including its matrix description.
    pub fn program_id(&self) -> Digest {
        self.id
    }
    pub fn verify(&self, statement: &Statement, header: &Header, proof: &Proof) -> Result<()> {
        self.decide_fresh(&self.verify_core(statement, header, proof)?)
    }
    pub fn verify_core(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
    ) -> Result<TemplateClaim> {
        Ok(self
            .reduce_child(statement, header, proof, None, None)?
            .0
            .tensor)
    }
    /// Recovers the twelve round-matrix evaluations for an honest child's advice.
    pub fn child_obligations(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
    ) -> Result<ChildObligations> {
        Ok(self.reduce_child(statement, header, proof, None, None)?.0)
    }
    /// Verifies the proof conditional on T and the returned K obligations.
    pub fn defer_child(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
        advice: &[E],
    ) -> Result<ChildObligations> {
        Ok(self
            .reduce_child(statement, header, proof, Some(advice), None)?
            .0)
    }
    #[cfg(feature = "prover")]
    pub(crate) fn trace_child(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
        trace: &mut round_matrix::ChildTrace,
    ) -> Result<ChildObligations> {
        let (checked, read) = self.reduce_child(statement, header, proof, None, None)?;
        let advice = checked.keccak.iter().map(|q| q.value).collect::<Vec<_>>();
        self.reduce_child(
            statement,
            header,
            proof,
            Some(&advice),
            Some((&read.scalars, trace)),
        )?;
        trace.read = read;
        Ok(checked)
    }
    fn reduce_child(
        &self,
        statement: &Statement,
        header: &Header,
        proof: &Proof,
        advice: Option<&[E]>,
        trace: Option<(&[E], &mut round_matrix::ChildTrace)>,
    ) -> Result<(ChildObligations, leanvm_verifier::Read)> {
        let mut projections = round_matrix::Projections {
            advice,
            trace,
            ..Default::default()
        };
        let s = Shape::new(self, statement, header)?;
        // The same logical leaf can be encoded with different zero-prefix lengths.
        // The opening authenticates the whole reconstructed leaf. A recursive witness
        // likewise carries the whole leaf, which always has a full-width encoding.
        let (&lanes, bytes) = proof
            .split_last()
            .ok_or(crate::Error::Statement("empty execution proof"))?;
        let lanes = usize::from(lanes);
        require(
            (1..=1 << leanvm_verifier::INITIAL_FOLDING_FACTOR).contains(&lanes),
            "WHIR level-zero lane count",
        )?;
        let mut t = ProofTranscript::new(
            bytes,
            self.id,
            header.digest(statement),
            projections.trace.is_none(),
        );
        let root = Digest::from_halves(t.next_scalar()?, t.next_scalar()?);
        let ood = leanvm_verifier::read_ood(&mut t, s.stack, leanvm_verifier::OOD_GRINDING_BITS)?;
        #[cfg(feature = "bitz")]
        let products = bitz::verify(&mut t, &s, projections.trace.is_some())?;
        let prefix = keccak::read(&mut t, &s, &mut projections)?;
        if let Some((_, trace)) = &mut projections.trace {
            trace.prefix_end = t.scalars_read();
        }
        let quadratic::Reduction {
            operands,
            y,
            z0,
            value,
            endpoints,
        } = quadratic::reduce(&mut t, &s, prefix, &mut projections)?;
        #[cfg(feature = "profile-verifier")]
        let affine = tracing::info_span!("Verify affine contraction").entered();
        let linear = sumcheck::verify(&mut t, value, 1 + s.x() + s.z(), 2)?;
        let mut u = linear.point;
        let z = u.split_off(1 + s.x());
        let m = t.next_scalar()?;
        let p = t.next_scalar()?;
        let support = s.support(&y, &z);
        require(
            linear.value == m * ((ONE + u[0]) * p + u[0] * eq_index(&u[1..], 0) * support),
            "tiled universal affine contraction",
        )?;
        let logical = LocalPoint {
            a: u[1..].to_vec(),
            y,
            z: z.clone(),
        };
        let claim = TemplateClaim {
            identity: self.id,
            operands,
            u,
            z0,
            z,
            value: m,
        };
        #[cfg(feature = "profile-verifier")]
        drop(affine);
        close(
            &mut t,
            &s,
            root,
            lanes,
            ood,
            &logical,
            p,
            endpoints,
            #[cfg(feature = "bitz")]
            products,
            projections.trace.as_mut().map(|(_, t)| &mut **t),
        )?;
        let read = t.finish()?;
        require(
            advice.is_none_or(|v| v.len() == projections.claims.len()),
            "Keccak matrix advice length",
        )?;
        Ok((
            ChildObligations {
                tensor: claim,
                keccak: projections.claims,
            },
            read,
        ))
    }
}
#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "Verify tiling and PCS", skip_all)
)]
fn close(
    t: &mut ProofTranscript,
    s: &Shape,
    root: Digest,
    lanes: usize,
    ood: leanvm_verifier::StackClaim<'static>,
    r: &LocalPoint,
    p: E,
    endpoints: Option<[keccak::Opening; 2]>,
    #[cfg(feature = "bitz")] products: Option<sumcheck::EvaluationClaim>,
    mut trace: Option<&mut round_matrix::ChildTrace>,
) -> Result<()> {
    let width = usize::from(s.header.word_bits);
    let extra = endpoints
        .into_iter()
        .flatten()
        .map(|(r, v)| (r, v, t.sample()))
        .collect::<Vec<_>>();
    if s.header.tiles.is_empty() {
        require(p == crate::transcript::ZERO, "empty initial tiling")?;

        require(
            extra.iter().all(|(_, v, _)| *v == crate::transcript::ZERO),
            "empty Keccak bit witness",
        )?;
    }
    let target = p + extra.iter().map(|(_, v, w)| *v * *w).sum::<E>();
    #[cfg(feature = "bitz")]
    let products = products.map(|o| (o, t.sample()));
    #[cfg(feature = "bitz")]
    let target = target
        + products
            .as_ref()
            .map_or(crate::transcript::ZERO, |(o, mix)| o.value * *mix);
    let open = sumcheck::verify(t, target, width + 6, 2)?;
    let v = t.next_scalar()?;
    let mut record = |kind, p: &LocalPoint, source: &[E], value| {
        if let Some(trace) = trace.as_deref_mut() {
            trace.tiling.push(round_matrix::TileEvaluation {
                kind,
                axes: [p.a.clone(), p.y.clone(), p.z.clone(), source.to_vec()],
                value,
            });
        }
    };
    let (low, words) = open.point.split_at(6);
    let mut weight = s.initial(r, &open.point);
    record(0, r, &open.point, weight);
    for (i, (q, _, mix)) in extra.iter().enumerate() {
        let value = s.initial(q, &open.point);
        record(i + 1, q, &open.point, value);
        weight += *mix * value;
    }
    #[cfg(feature = "bitz")]
    if let Some((o, mix)) = products {
        for (base, point, scale) in bitz::pieces(s, &o.point) {
            let (low, high) = open.point.split_at(point.len());
            weight += mix
                * scale
                * crate::transcript::eq_eval(low, &point)
                * eq_index(high, base >> low.len());
        }
    }
    require(open.value == weight * v, "initial tiling")?;
    let slices = t.next_scalars(64)?;
    require(dot(&eq_kernel(low), &slices) == v, "tiled bit slices")?;
    #[cfg(feature = "profile-verifier")]
    let _pcs = tracing::info_span!("Verify WHIR opening").entered();
    let (target, weight) = leanvm_verifier::ring_switch::ring_switch(words.to_vec(), &slices, t)?;
    let claims: [leanvm_verifier::StackClaim; 2] = [
        (
            Box::new(move |x| weight(&x[..width]) * eq_index(&x[width..], 0)),
            target,
        ),
        ood,
    ];
    #[cfg(feature = "prover")]
    if let Some(collector) = trace {
        collector.whir =
            whir_trace::read(t, root, s.stack, lanes, s.statement.log_inv_rate as usize)?;
        return Ok(());
    }
    leanvm_verifier::verify_stacked_opening(
        t,
        root,
        s.stack,
        lanes,
        s.statement.log_inv_rate as usize,
        &claims,
    )?;
    Ok(())
}
