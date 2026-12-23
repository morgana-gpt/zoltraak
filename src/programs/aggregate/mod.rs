//! One program key for direct XMSS verification and recursive aggregation.
//! The statement contains the ordered public-key/message rows and point
//! openings of the program tensor and the 1,600-wire Keccak linear map.
//! A node verifies a signature on a singleton, or verifies a child proof
//! over a proper contiguous subrange with at least two rows. One quadratic
//! sumcheck folds every child’s carried openings and fresh obligations.
//! The final receiver supplies the public rows to [`AggregateProgram::verify`].
pub type Claim = [u64; 8];
// Resolve the few backend-specific components at compile time. The gate,
// transcript, folding and WHIR equations are shared by the two topologies.
macro_rules! circuit_part {
    ($part:literal) => {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/programs/aggregate/components/",
            $part,
            ".rs"
        ));
    };
}
macro_rules! word_tests { ($($test:item)*) => { $($test)* }; }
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
use crate::{Digest, E, Error, Program, Proof, Result, Statement, Verifier};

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
    recursive_witness: Option<field::RecursiveKernel>,
    partition: partition::Partition,
    recursive_kernels: Vec<field::Linked>,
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

/// Combine two sparse tensors. The tuple width is shared across components,
/// so increasing it changes the stride between successive bus slots.
fn link(prefix: &crate::verifier::Program, suffix: Program) -> Result<crate::verifier::Program> {
    use crate::verifier::{Channel, Program};
    let mut p = Program::from_rcs(&suffix, prefix.profile)?;
    let a = fold::Layout::from(prefix);
    let b = fold::Layout::from(&p);
    let width = a.word_bits.max(b.word_bits);
    let append = |t: &mut [crate::verifier::Entry], old: usize, offset: u32| {
        for e in t {
            e.component += offset;
            if matches!(e.channel, Channel::Left | Channel::Right) {
                let slot = e.row >> old;
                let lane = e.row & ((1 << old) - 1);
                e.row = (slot << width) | lane;
            }
        }
    };
    append(&mut p.tensor, b.word_bits, a.components as u32);
    let mut tensor = prefix.tensor.clone();
    append(&mut tensor, a.word_bits, 0);
    tensor.append(&mut p.tensor);
    p.tensor = tensor;
    p.components.splice(..0, prefix.components.iter().copied());
    p.input_bits = p.input_bits.max(prefix.input_bits);
    p.output_bits = p
        .output_bits
        .max(prefix.output_bits)
        .max((width + a.slots.max(b.slots)) as u8);
    p.tuple_words = p.tuple_words.max(prefix.tuple_words);
    p.validate()?;
    Ok(p)
}

impl AggregateProgram {
    /// Emits the recursively linked witness kernels for this application key.
    pub fn recursive_witness_source(&self) -> Result<String> {
        use std::fmt::Write;

        let kernels: Vec<_> = self
            .recursive_kernels
            .iter()
            .map(field::linked_kernel)
            .collect();
        let mut source = crate::dsl::rust_recursive_witness(&kernels)?;
        writeln!(
            source,
            "\npub const PROGRAM_ID: [u8; 32] = {:?};",
            self.verifier.program_id().0
        )
        .expect("writing to a string cannot fail");
        Ok(source)
    }
    /// Link an extracted affine partition program to the recursive verifier.
    /// The producer receives the final layout after all components are linked.
    pub fn new<M: crate::verifier::Matrix + 'static>(
        prefix: crate::verifier::Program,
        make_matrix: impl FnOnce(crate::verifier::Program) -> Result<M>,
    ) -> Result<Self> {
        let profile = Profile::default();

        prefix.validate()?;
        if prefix.profile != profile
            || prefix.components.len() != partition::ROOT
            || !prefix.components[partition::PERM].keccak
        {
            return Err(Error::Statement("unexpected affine recursion prefix"));
        }
        let mut shape = fold::Layout::from(&prefix);
        let mut metadata = prefix.components.clone();
        // The verifier's own matrix dimensions affect its public opening size.
        for _ in 0..12 {
            let mut source = field::Assembly::new();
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
            let (source, recursive_kernels) = source.finish()?;
            let program = link(&prefix, source)?;
            let next = fold::Layout::from(&program);
            if shape == next && metadata == program.components {
                return Ok(Self {
                    #[cfg(feature = "prover")]
                    recursive_witness: None,
                    verifier: Verifier::new(make_matrix(program)?)?,
                    partition,
                    recursive_kernels,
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
pub use field::{RecursiveHost, RecursiveKernel};
#[cfg(feature = "prover")]
pub use prove::{PreparedChildren, Segment};
