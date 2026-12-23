//! One program key for direct XMSS verification and recursive aggregation.
//! The statement contains the ordered public-key/message rows and point
//! openings of the program tensor and the 1,600-wire Keccak linear map.
//! A node verifies a signature on a singleton, or verifies a child proof
//! over a proper contiguous subrange with at least two rows. One quadratic
//! sumcheck folds every child’s carried openings and fresh obligations.
//! The final receiver supplies the public rows to [`AggregateProgram::verify`].
pub type Claim = [u64; 8];
const DIRECT: bool = false;
mod child;
mod closing;
mod common;
mod field;
mod fold;
mod gate;
mod header;
mod keccak;
mod merkle;
mod partition;
mod shape;
mod sponge;
mod tiling;
mod transcript;
mod whir;
use crate::verifier::{Accumulator, Header, MatrixPair, Profile};
use crate::{Digest, E, Error, Proof, Result, Statement, Verifier};

const WIRES: usize = 11;
/// The WHIR schedule embedded in the recursive child verifier.
pub const CHILD_LOG_INV_RATE: usize = 2;
/// Root component of the recursive partition walk.
pub const ENTRY: u32 = partition::ROOT as u32;

/// The child proof is always interpreted under the same prepared application key.
/// The public signature pairs remain in the statement's ordered public tuples.
#[derive(Clone)]
pub struct NodeProof {
    pub statement: Statement,
    pub header: Header,
    pub proof: Proof,
}

/// One fixed point of the circuit layout, including its own verifier.
#[cfg_attr(not(feature = "prover"), allow(dead_code))]
pub struct AggregateProgram {
    pub verifier: Verifier,
    #[cfg(feature = "prover")]
    images: crate::dsl::build::images::FrameImages,
    partition: partition::Partition,
    fold: fold::Fold,
    intake: child::Intake,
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

fn read_output(key: &Verifier, st: &Statement) -> Result<MatrixPair> {
    let bad = || Error::Statement("aggregate public statement");
    let dimension = key.program().tensor_dimension();
    let entry = st.left.first().ok_or_else(bad)?;
    if !entry.starts_with(&[0, u64::from(ENTRY)]) {
        return Err(bad());
    }
    let words = &entry[2..];
    if words.len() != 5 + 2 * (dimension + 2 * WIRES + 2)
        || words[0] != (st.left.len() - 1) as u64
        || words[0] > u64::from(u32::MAX)
        || words[1..5] != key.program_id().words()
        || !matches!(st.log_inv_rate, 1 | 2)
        || !st.right.is_empty()
        || st.left[1..]
            .iter()
            .enumerate()
            .any(|(i, row)| row.len() != 10 || row[..2] != [2, i as u64])
    {
        return Err(bad());
    }
    let fields = words[5..]
        .chunks_exact(2)
        .map(|p| E::new(p[0], p[1]))
        .collect::<Vec<_>>();
    Ok(MatrixPair {
        tensor: Accumulator {
            program_id: key.program_id(),
            point: fields[..dimension].to_vec(),
            value: fields[dimension],
        },
        keccak_point: fields[dimension + 1..fields.len() - 1]
            .try_into()
            .map_err(|_| bad())?,
        keccak_value: fields[fields.len() - 1],
    })
}

impl AggregateProgram {
    /// Append the recursive verifier to the extracted XMSS and partition
    /// components. The entry consumes the openings of this very same key.
    pub fn new(mut built: crate::dsl::build::BuiltProgram) -> Result<Self> {
        let profile = Profile::default();

        let prefix = built.layout(profile)?;
        if prefix.components.len() != partition::ROOT || !prefix.components[partition::PERM].keccak
        {
            return Err(Error::Statement("unexpected affine recursion prefix"));
        }
        let mut shape = fold::Layout::from(&prefix);
        let mut metadata = prefix.components.clone();
        // The verifier's own matrix dimensions affect its public opening size.
        for _ in 0..12 {
            built.components.truncate(partition::ROOT);
            let mut source = field::Assembly::from_program(built);
            let neutral = MatrixPair::neutral(Digest([0; 32]), shape.tensor(), shape.a);
            let partition = partition::build(
                &mut source,
                &public_input(neutral.tensor.program_id, 0, &neutral),
            );
            let fold = fold::Fold::build(&mut source, shape);
            let intake = child::Intake::build(&mut source, shape);
            let layers = keccak::Layers::build(&mut source, profile.y_max as usize);
            let sponge = sponge::Prefix::build(&mut source, profile.y_max as usize);
            // Even a two-signature child supplies all pre-Keccak rounds.
            let heading = header::Heading::build(
                &mut source,
                shape,
                gate::BEFORE_KECCAK,
                CHILD_LOG_INV_RATE,
            )?;
            let bounds = shape::Bounds::build(&mut source, shape, &metadata);
            let tiles = tiling::Tiles::build(&mut source, shape, &metadata);
            let merkle = merkle::Rows::build(&mut source);
            let ledger = transcript::Schedule::build(&mut source);
            let common = common::Phases::build(&mut source, shape);
            let gate = gate::Gate::build(&mut source, shape);
            let closing = closing::Closing::build(&mut source, shape);
            let whir = whir::Opening::build(&mut source, CHILD_LOG_INV_RATE);
            built = source.finish();
            let program = built.layout(profile)?;
            let next = fold::Layout::from(&program);
            if shape == next && metadata == program.components {
                return Ok(Self {
                    #[cfg(feature = "prover")]
                    images: crate::dsl::build::images::FrameImages::new(
                        &built.components[partition::ROOT..],
                    ),
                    verifier: Verifier::vspark(&built, profile)?,
                    partition,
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
                });
            }
            shape = next;
            metadata = program.components;
        }
        Err(Error::Statement("recursive layout did not converge"))
    }

    /// Final receiver decision, including the two carried matrix openings.
    pub fn verify(&self, pairs: &[Claim], node: &NodeProof) -> Result<MatrixPair> {
        let carried = read_output(&self.verifier, &node.statement)?;
        if !pairs
            .iter()
            .map(Claim::as_slice)
            .eq(node.statement.left[1..].iter().map(|r| &r[2..]))
        {
            return Err(Error::Statement("aggregate signature rows"));
        }
        self.verifier
            .verify(&node.statement, &node.header, &node.proof)?;
        self.verifier.decide_pair(&carried)?;
        Ok(carried)
    }
}

#[cfg(feature = "prover")]
mod prove;
#[cfg(feature = "prover")]
pub use prove::{PreparedChildren, Segment};
