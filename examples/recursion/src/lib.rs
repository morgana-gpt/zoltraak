//! Host-side assembly of XMSS signatures and recursive proof ranges.
use rcs::programs::ranges::{FIRST_NATIVE, PERM, SHORT_HASH};
const _: () = {
    assert!(wg1::COMPONENT_IDS.len() == FIRST_NATIVE);
    assert!(wg1::id!(program::short_hash) == SHORT_HASH);
    assert!(wg1::id!(rcs::dsl::build::custom::keccak) == PERM);
};

use rcs::{dsl::build::Program, programs::aggregate::AggregateProgram};

pub fn application() -> rcs::Result<AggregateProgram> {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    AggregateProgram::new(built)
}

#[path = "../../xmss/src/input.rs"]
mod input;
pub use input::{Claim, Input};
#[path = "../../xmss/src/fixture.rs"]
pub mod fixture;

use lean_xmss::LeanXmssSignature;
use program::signature::Signature;
use rcs::{
    Result,
    programs::aggregate::{Claim as Words, NodeProof, PreparedChildren, Segment},
    verifier::Wg2,
};

/// A proof may mix local signatures and ordered, non-overlapping children.
#[derive(Clone, Copy)]
pub enum Part<'a> {
    Signature(&'a LeanXmssSignature),
    Proof(&'a NodeProof),
}

pub struct Witness {
    pub prepared: PreparedChildren,
    pub affine: wg2::Witness,
}

impl Witness {
    pub fn images(&self) -> Wg2<'_> {
        Wg2 {
            components: &self.affine.components,
            images: &self.affine.images,
            tuple_bits: &wg2::TUPLE_BITS,
        }
    }
}

// Feed a block at a time so only the current sponge state needs to be kept.
fn record_header(ordinal: u64, blocks: &[[u64; 35]], records: &mut wg2::Records) {
    let mut state = Signature::default();
    let mut input = [0; 61];
    input[0] = ordinal;
    for (j, block) in blocks.iter().enumerate() {
        let component = if j + 1 == blocks.len() {
            wg1::id!(program::last_block)
        } else {
            wg1::id!(program::absorb)
        };
        input[26..].copy_from_slice(block);
        let out = wg1::wg1_at_into::<25>(&mut state, component, &input, records);
        input[1..26].copy_from_slice(&out);
    }
}

fn record_rows(
    ordinal: u64,
    range: std::ops::Range<usize>,
    pairs: &[Words],
    records: &mut wg2::Records,
) {
    let mut state = Signature::default();
    for (i, address) in range.enumerate() {
        let mut row = [0; 11];
        row[..3].copy_from_slice(&[ordinal, i as u64, address as u64]);
        row[3..].copy_from_slice(&pairs[address]);
        wg1::wg1_at_into::<0>(&mut state, wg1::id!(program::row), &row, records);
    }
}

/// Prepare all native child reductions, then emit the corresponding ordered
/// affine records. A group of eight signatures amortizes WG1 setup for leaves.
pub fn witness(app: &AggregateProgram, pairs: &[Words], parts: &[Part<'_>]) -> Result<Witness> {
    let mut ordinals = Vec::with_capacity(parts.len());
    let mut total = 0;
    let segments = parts
        .iter()
        .map(|p| {
            ordinals.push(total);
            match p {
                Part::Signature(_) => Segment::Singleton,
                Part::Proof(proof) => {
                    total += 1;
                    Segment::Child(proof)
                }
            }
        })
        .collect::<Vec<_>>();
    let prepared = app.prepare_children(pairs, &segments)?;
    let key = app.verifier.program_id().words();
    let n = pairs.len() as u64;
    let width = if total == 0 { 8 } else { 1 };
    let mut groups = parallel::map_collect(parts.len().div_ceil(width), |group| {
        let mut records = wg2::Records::default();
        let mut empty = Signature::default();
        for i in group * width..parts.len().min((group + 1) * width) {
            let range = prepared.ranges[i].clone();
            let ordinal = ordinals[i];
            let mut args = [0; 16];
            args[..4].copy_from_slice(&[n, range.start as u64, ordinal, total]);
            args[4..8].copy_from_slice(&key);
            match parts[i] {
                Part::Signature(sig) => {
                    args[8..].copy_from_slice(&pairs[range.start]);
                    wg1::wg1_into(&mut input::signature(sig), &args, &mut records);
                }
                Part::Proof(_) => {
                    record_header(ordinal, &prepared.headers[ordinal as usize], &mut records);
                    args[8] = range.end as u64;
                    wg1::wg1_at_into::<0>(
                        &mut empty,
                        wg1::id!(program::span),
                        &args[..9],
                        &mut records,
                    );
                    record_rows(ordinal, range, pairs, &mut records);
                }
            }
        }
        records
    });
    let mut last = wg2::Records::default();
    let done = [&[n, total][..], &key].concat();
    wg1::wg1_at_into::<0>(
        &mut Signature::default(),
        wg1::id!(program::done),
        &done,
        &mut last,
    );
    groups.push(last);
    let affine = wg2::write_groups(&groups, None, |jobs| {
        parallel::chunks_mut(jobs, 1, |_, job| job[0].run());
    });
    Ok(Witness { prepared, affine })
}

/// Children use the rate fixed by the recursive verifier. A final root can use log_inv_rate = 1.
pub fn prove(
    app: &AggregateProgram,
    pairs: &[Words],
    parts: &[Part<'_>],
    rate: u32,
) -> Result<NodeProof> {
    let w = witness(app, pairs, parts)?;
    let (st, h, words) = app.pack_prepared(pairs, &w.prepared, w.images(), rate)?;
    app.prove_packed(st, h, words, &w.prepared, w.images())
}
