//! Prove an execution from its compact word table under a prepared tiled key.
#[cfg(feature = "bitz")]
mod bitz_open;
mod chi;
mod cubic;
mod fold;
mod generated;
pub use generated::Wg2;
mod layer;
mod open;
mod pack;
#[cfg(feature = "recursion")]
pub(crate) use pack::wg2_frames;
#[cfg(any(feature = "recursion", feature = "xmss-root"))]
pub(crate) use pack::{KeccakInputBlocks, pack_recursive_frames};
pub use pack::{pack_frames, pack_wg2};
mod poly;
mod prefix;
mod rs64;
mod tables;
mod tiles;
use super::{shape::Shape, *};
use crate::transcript::grinding_bits;
pub(super) use fold::FoldAxes;
pub use fold::{FoldProfile, MatrixProfile};
use primitives::{
    field::{F64, F128},
    multilinear::eq_table,
    transcript::ProverState,
};
use tables::Part;
pub(super) use tables::PreparedMaps;
fn query(ps: &mut ProverState, n: usize) -> Vec<F128> {
    ps.grind(grinding_bits(n as u128));
    ps.sample_vec(n)
}
fn scalars(v: &[F128]) -> Vec<E> {
    v.iter().copied().map(scalar).collect()
}

/// Optional scratch for sequential proofs. A large Mul256 batch can leave
/// several GiB allocated. Drop the workspace to release it between batches.
/// Each proof constructs a fresh transcript and overwrites the scratch it uses.
/// Unused capacity may still hold data from previous witnesses.
#[derive(Default)]
pub struct ProverWorkspace {
    #[cfg(feature = "bitz")]
    mul256: zoltraak_bitz::Workspace,
}

impl ProverWorkspace {
    /// Total bytes held between calls, excluding the key and caller's inputs.
    pub fn scratch_bytes(&self) -> usize {
        #[cfg(feature = "bitz")]
        return self.mul256.scratch_bytes();
        #[cfg(not(feature = "bitz"))]
        0
    }

    /// Like [`Verifier::prove_owned`], retaining scratch for the next proof.
    pub fn prove_owned(
        &mut self,
        key: &Verifier,
        st: &Statement,
        header: &Header,
        words: Vec<u64>,
    ) -> Result<Proof> {
        key.prove_words(st, header, words.into(), None, Some(self))
    }

    /// Like [`Verifier::prove_wg2`], retaining scratch for the next proof.
    pub fn prove_wg2(
        &mut self,
        key: &Verifier,
        st: &Statement,
        header: &Header,
        words: Vec<u64>,
        wg2: Wg2<'_>,
    ) -> Result<Proof> {
        key.prove_words(
            st,
            header,
            words.into(),
            Some(vec![wg2.batch()]),
            Some(self),
        )
    }
}

impl Verifier {
    pub fn prove(&self, st: &Statement, header: &Header, words: &[u64]) -> Result<Proof> {
        self.prove_words(st, header, words.into(), None, None)
    }

    /// Transfers the packed witness buffer directly to the commitment and opening.
    pub fn prove_owned(&self, st: &Statement, header: &Header, words: Vec<u64>) -> Result<Proof> {
        self.prove_words(st, header, words.into(), None, None)
    }

    /// Consume the same commitment as prove_owned while taking the ordinary
    /// gate and permutation images directly from the generated WG2 writer.
    pub fn prove_wg2(
        &self,
        st: &Statement,
        header: &Header,
        words: Vec<u64>,
        wg2: Wg2<'_>,
    ) -> Result<Proof> {
        self.prove_words(st, header, words.into(), Some(vec![wg2.batch()]), None)
    }

    /// Consume generated images, releasing each family after its last
    /// read. Supply the header and words returned by [`pack_wg2`] for these
    /// images. Complete word tiles can then also serve as the input to the
    /// universal contraction. Use [`Self::prove_wg2`] to reuse the storage.
    pub fn prove_wg2_owned(
        &self,
        st: &Statement,
        header: &Header,
        words: Vec<u64>,
        wg2: Wg2<'_, zoltraak_witness_runtime::allocation::Images<Box<[u64]>>>,
        workspace: Option<&mut ProverWorkspace>,
    ) -> Result<Proof> {
        self.prove_words(st, header, words.into(), Some(vec![wg2.batch()]), workspace)
    }

    #[cfg(feature = "recursion")]
    pub(crate) fn prove_wg2_parts(
        &self,
        st: &Statement,
        header: &Header,
        words: Vec<u64>,
        batches: &[Wg2<'_>],
    ) -> Result<Proof> {
        self.prove_words(
            st,
            header,
            words.into(),
            Some(batches.iter().copied().map(Wg2::batch).collect()),
            None,
        )
    }

    fn prove_words(
        &self,
        st: &Statement,
        header: &Header,
        words: std::borrow::Cow<'_, [u64]>,
        wg2: Option<Vec<generated::Batch<'_>>>,
        _workspace: Option<&mut ProverWorkspace>,
    ) -> Result<Proof> {
        shape::ensure(
            wg2.is_some() || self.wg2_only.is_none(),
            "WG2-only key requires generated images",
        )?;
        let s = Shape::new(self, st, header)?;
        let generated = wg2
            .map(|batches| generated::Batch::collect(&batches, &s))
            .transpose()?;
        let n = 1 << header.word_bits;
        let live = words.len();
        shape::ensure(live <= n, "tiled witness exceeds word table")?;
        let (mut parts, maps) = tracing::info_span!("Tiled scatter and linear maps")
            .in_scope(|| tables::scatter(&s, &words, generated.as_deref()));
        drop(generated);
        generated::Consumed::Field.release(&mut parts);
        let rate = st.log_inv_rate as usize;
        // WHIR commits whole lanes. Every subsequent lane is implicitly zero.
        let written = stack_words(live, s.stack);
        let mut stack = match words {
            std::borrow::Cow::Owned(buf) => buf,
            std::borrow::Cow::Borrowed(slice) => {
                let mut buf = Vec::with_capacity(written);
                buf.extend_from_slice(slice);
                buf
            }
        };
        stack.resize(written, 0);
        let stack: Vec<_> = stack.into_iter().map(F64).collect();
        let (commitment, committed) = tracing::info_span!("Tiled commitment")
            .in_scope(|| pcs::whir::commit(&stack, s.stack, rate));
        let mut ps = ProverState::new(self.id.words(), header.digest(st).words());
        ps.add_root(&commitment.root);
        let ood = pcs::ood::ood_sample(&mut ps, &stack, s.stack);
        #[cfg(feature = "bitz")]
        let products = tracing::info_span!("Mul256 reduction").in_scope(|| {
            bitz_open::prove(
                &mut ps,
                &s,
                &stack[..live],
                _workspace.map(|w| &mut w.mul256),
            )
        })?;
        let prefix = tracing::info_span!("Tiled paired Keccak rounds 11 through 1")
            .in_scope(|| prefix::prove(&mut ps, &s, &parts));
        let (ops, y, z, endpoints) = tracing::info_span!("Tiled common quadratic layer")
            .in_scope(|| layer::prove(&mut ps, &s, &mut parts, prefix, maps, &stack[..live]));
        let r = tracing::info_span!("Tiled universal contraction")
            .in_scope(|| open::universal(&mut ps, &s, &parts, &stack[..live], &ops, &y, &z));
        drop(parts);
        let ring = tracing::info_span!("Initial tiling").in_scope(|| {
            tiles::claims(
                &mut ps,
                &s,
                &stack[..live],
                &r,
                endpoints.as_ref(),
                #[cfg(feature = "bitz")]
                products,
            )
        });
        let config = leanvm_verifier::derive_config(s.stack, rate).unwrap();
        tracing::info_span!("Tiled PCS opening").in_scope(|| {
            pcs::stack_open::open_batch_mixed_whir_stacked(
                &mut ps,
                s.stack,
                stack,
                committed,
                &config,
                &[ood],
                &ring,
            )
        });
        let mut proof = ps.into_proof();
        let lanes = written >> (s.stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
        proof.push(u8::try_from(lanes).expect("WHIR level zero has 64 lanes"));
        Ok(proof)
    }
}

fn stack_words(live: usize, stack_log: usize) -> usize {
    let lane = 1 << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    live.max(1).next_multiple_of(lane)
}

pub(crate) fn native(x: crate::E) -> F128 {
    F128::new(x.c0, x.c1)
}
pub(crate) fn scalar(x: F128) -> crate::E {
    crate::E::new(x.c0, x.c1)
}
pub(crate) fn native_point(p: &[crate::E]) -> Vec<F128> {
    p.iter().copied().map(native).collect()
}
pub(crate) fn eq_index(p: &[F128], i: usize) -> F128 {
    p.iter().enumerate().fold(F128::ONE, |v, (b, &r)| {
        v * if i >> b & 1 == 1 { r } else { F128::ONE + r }
    })
}
