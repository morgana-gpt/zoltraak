//! A fixed fan-in root for sixteen proofs of one standalone XMSS program.
//!
//! Each child contributes an ordered list of public XMSS claims. The root
//! checks the transcripts, gate reductions, instance layouts, Merkle paths
//! and WHIR openings. A single fold reduces the remaining map evaluations
//! to one XMSS tensor opening and one Keccak opening. A parent can carry
//! the pair returned by [XmssRoot::verify_deferred]. The last receiver
//! checks both openings with [XmssRoot::verify].
// Resolve the few backend-specific components at compile time. The gate,
// transcript, folding and WHIR equations are shared by the two topologies.
macro_rules! circuit_part {
    ($part:literal) => {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/programs/xmss_root/components/",
            $part,
            ".rs"
        ));
    };
}

macro_rules! word_tests {
    ($($test:item)*) => {};
}
const DIRECT: bool = true;
pub const FAN_IN: usize = 16;
pub const CHILD_LOG_INV_RATE: usize = 1;
pub type Claim = [u64; 8];
/// The standalone registry starts with the four WOTS chain entries.
const ENTRY: u32 = 4;
mod child;
#[path = "../aggregate/closing.rs"]
mod closing;
#[path = "../aggregate/common.rs"]
mod common;
mod field;
#[path = "../aggregate/fold.rs"]
mod fold;
#[path = "../aggregate/gate.rs"]
mod gate;
#[path = "../aggregate/header.rs"]
mod header;
#[path = "../aggregate/keccak.rs"]
mod keccak;
#[path = "../aggregate/merkle.rs"]
mod merkle;
mod partition;
#[path = "../aggregate/shape.rs"]
mod shape;
#[path = "../aggregate/sponge.rs"]
mod sponge;
#[path = "../aggregate/tiling.rs"]
mod tiling;
#[path = "../aggregate/transcript.rs"]
mod transcript;
#[path = "../aggregate/whir.rs"]
mod whir;

use crate::{
    Digest, Error, Proof, Result, Statement, Verifier,
    verifier::{Header, MatrixPair, Profile},
};
#[derive(Clone)]
pub struct NodeProof {
    pub statement: Statement,
    pub header: Header,
    pub proof: Proof,
}

/// The inner claim is part of the public statement of the root proof.
#[derive(Clone)]
pub struct RootProof {
    pub counts: Vec<u32>,
    pub header: Header,
    pub proof: Proof,
    pub inner: MatrixPair,
}

#[cfg_attr(not(feature = "prover"), allow(dead_code))]
pub struct XmssRoot {
    rate: usize,
    verifier: Verifier,
    outer: Verifier,
    #[cfg(feature = "prover")]
    images: crate::dsl::build::images::FrameImages,
    rows: partition::PublicRows,
    fold: fold::Fold,
    intake: field::Kernel,
    layers: keccak::Layers,
    sponge: sponge::Prefix,
    heading: header::Heading,
    bounds: shape::Bounds,
    tiles: tiling::Tiles,
    merkle: merkle::Rows,
    ledger: transcript::Schedule,
    common: common::Phases,
    gate: gate::Gate,
    closing: closing::Closing,
    whir: whir::Opening,
}

#[cfg(feature = "prover")]
fn permutation_frame(out: &mut [Vec<Vec<u64>>], id: usize, args: &[u64]) -> Result<Vec<u64>> {
    if id != partition::PERM {
        return Err(Error::Statement("unexpected recursive permutation call"));
    }
    let input: [u64; 25] = args
        .try_into()
        .map_err(|_| Error::Statement("permutation input"))?;
    let mut value = input;
    keccak256::keccak_f(&mut value);
    out[id].push([value, input].concat());
    Ok(value.to_vec())
}

fn public_input(id: Digest, n: u32, pair: &MatrixPair) -> Vec<u64> {
    [u64::from(n)]
        .into_iter()
        .chain(id.words())
        .chain(
            pair.tensor
                .point
                .iter()
                .chain([&pair.tensor.value])
                .chain(&pair.keccak_point)
                .chain([&pair.keccak_value])
                .flat_map(|x| [x.c0, x.c1]),
        )
        .collect()
}

impl XmssRoot {
    pub fn new(verifier: Verifier) -> Result<Self> {
        Self::with_child_rate(verifier, CHILD_LOG_INV_RATE)
    }
    /// The rate is part of the root key. Every child uses its fixed WHIR ladder.
    pub fn with_child_rate(verifier: Verifier, rate: usize) -> Result<Self> {
        if !matches!(rate, 1 | 2) {
            return Err(Error::Statement("unsupported XMSS child log inverse rate"));
        }
        let profile = Profile::default();
        let program = verifier.program();
        let shape = fold::Layout::from(program);
        if program.profile != profile
            || shape.components != 9
            || !program.components[8].keccak
            || shape.gamma != 52
            || shape.x < 13
            || shape.a < 6
            || program
                .components
                .iter()
                .any(|c| c.view != crate::verifier::View::Bit || c.boolean_words.is_some())
        {
            return Err(Error::Statement("unsupported standalone XMSS program"));
        }
        let metadata = &program.components;
        let mut source = field::Assembly::new();
        let rows = partition::PublicRows::build(&mut source);
        let fold = fold::Fold::build(&mut source, shape);
        let intake = child::build(&mut source, &verifier.empty_matrix_pair()?);
        let layers = keccak::Layers::build(&mut source, profile.y_max as usize);
        let sponge = sponge::Prefix::build(&mut source, profile.y_max as usize);
        // Even one signature supplies all pre-Keccak rounds.
        let heading = header::Heading::build(&mut source, shape, gate::BEFORE_KECCAK, rate)?;
        let bounds = shape::Bounds::build(&mut source, shape, metadata);
        let tiles = tiling::Tiles::build(&mut source, shape, metadata);
        let merkle = merkle::Rows::build(&mut source);
        let ledger = transcript::Schedule::build(&mut source);
        let common = common::Phases::build(&mut source, shape);
        let gate = gate::Gate::build(&mut source, shape);
        let closing = closing::Closing::build(&mut source, shape);
        let whir = whir::Opening::build(&mut source, rate);

        let built = source.finish();
        #[cfg(feature = "prover")]
        let images = crate::dsl::build::images::FrameImages::new(&built);
        let outer = Verifier::vspark(&built, profile)?;
        Ok(Self {
            #[cfg(feature = "prover")]
            images,
            rate,
            verifier,
            outer,
            rows,
            fold,
            intake,
            layers,
            sponge,
            heading,
            bounds,
            tiles,
            merkle,
            ledger,
            common,
            gate,
            closing,
            whir,
        })
    }

    pub fn inner_key(&self) -> &Verifier {
        &self.verifier
    }
    pub fn root_key(&self) -> &Verifier {
        &self.outer
    }

    /// Rebuild the public statement from the application inputs. The proof
    /// does not carry a second copy of the public keys and messages.
    pub fn statement(
        &self,
        groups: [&[Claim]; FAN_IN],
        output: &MatrixPair,
        counts: Vec<u32>,
    ) -> Result<Statement> {
        let id = self.verifier.program_id();
        if output.tensor.program_id != id
            || output.tensor.point.len() != self.verifier.program().tensor_dimension()
        {
            return Err(Error::Statement("wrong inner program or point dimension"));
        }
        let mut left = vec![
            [
                vec![partition::OUTPUT],
                public_input(id, FAN_IN as u32, output),
            ]
            .concat(),
        ];
        for (i, group) in groups.iter().enumerate() {
            if group.is_empty() || group.len() > u32::MAX as usize {
                return Err(Error::Statement("invalid XMSS child size"));
            }
            left.push(
                [
                    &[child::INPUT, i as u64, group.len() as u64][..],
                    &id.words(),
                ]
                .concat(),
            );
            for (j, row) in group.iter().enumerate() {
                left.push([&[partition::INPUT, i as u64, j as u64][..], row].concat());
            }
        }
        Ok(Statement {
            counts,
            left,
            right: vec![],
            log_inv_rate: 1,
        })
    }
    /// Authenticate the root and expose the folded XMSS obligation to a parent.
    pub fn verify_deferred(
        &self,
        groups: [&[Claim]; FAN_IN],
        proof: &RootProof,
    ) -> Result<MatrixPair> {
        let st = self.statement(groups, &proof.inner, proof.counts.clone())?;
        self.outer.verify(&st, &proof.header, &proof.proof)?;
        Ok(proof.inner.clone())
    }
    /// The final receiver also evaluates both accumulated inner maps.
    pub fn verify(&self, groups: [&[Claim]; FAN_IN], proof: &RootProof) -> Result<()> {
        let pair = self.verify_deferred(groups, proof)?;
        self.verifier.decide_pair(&pair)
    }
}

#[cfg(feature = "prover")]
mod prove;
