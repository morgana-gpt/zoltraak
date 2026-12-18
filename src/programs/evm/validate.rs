//! Evaluate concrete local constraints on a produced witness.
//! This is a runtime rejection path, independent of the witness recipes.
use crate::description::{AffineBit, FieldAffine, Relation};
use crate::{E, Error, ErrorPath, ErrorType, Result};

fn rejected(reason: &str) -> Error {
    Error::new(
        ErrorPath::ComponentCheck,
        ErrorType::ProofRejected,
        reason.to_owned(),
    )
}

pub(super) fn bit(form: &AffineBit, frame: &[u64]) -> bool {
    form.terms.iter().fold(form.constant, |value, &i| {
        value ^ (frame[i as usize / 64] >> (i % 64) & 1 != 0)
    })
}

fn field(form: &FieldAffine, frame: &[u64], prefix: usize) -> E {
    form.terms.iter().fold(
        E::new(form.constant[0], form.constant[1]),
        |value, &(i, coefficient)| {
            let index = i as usize;
            let word = if index < prefix * 64 {
                frame[index / 64] >> (index % 64) & 1
            } else {
                frame[index - prefix * 64 + prefix]
            };
            value + E::new(coefficient[0], coefficient[1]) * E::new(word, 0)
        },
    )
}

/// Materialized permutation tuples from an executed EVM witness. Evaluate
/// local equations first with local_frames. These tuples can then be used
/// by a resource coordinator or an external boundary-balancing check.
pub struct WordMessages {
    pub sends: Vec<Vec<u64>>,
    pub receives: Vec<Vec<u64>>,
}

pub fn word_messages(source: &crate::Program, frames: &[Vec<Vec<u64>>]) -> Result<WordMessages> {
    if source.components.len() != frames.len() {
        return Err(rejected("component frame count"));
    }
    let mut messages = WordMessages {
        sends: vec![],
        receives: vec![],
    };
    for (component, frames) in source.components.iter().zip(frames) {
        for frame in frames {
            if frame.len() != component.witness_words as usize {
                return Err(rejected("witness frame width"));
            }
            for (tuples, destination) in [
                (&component.left, &mut messages.sends),
                (&component.right, &mut messages.receives),
            ] {
                for tuple in tuples {
                    destination.push(tuple.iter().map(|word| word.evaluate(frame)).collect());
                }
            }
        }
    }
    Ok(messages)
}

pub fn local_frames(source: &crate::Program, frames: &[Vec<Vec<u64>>]) -> Result<()> {
    if source.components.len() != frames.len() {
        return Err(rejected("component frame count"));
    }
    for (component, frames) in source.components.iter().zip(frames) {
        for frame in frames {
            if frame.len() != component.witness_words as usize {
                return Err(rejected("witness frame width"));
            }
            let (boolean, native, prefix) = match &component.relation {
                Relation::R1cs { constraints } => (Some(constraints), &[][..], frame.len()),
                Relation::MixedR1cs {
                    boolean_words,
                    constraints,
                    rows,
                } => (Some(constraints), rows.as_slice(), *boolean_words as usize),
                Relation::FieldR1cs { rows } => (None, rows.as_slice(), 0),
                Relation::Mul256 => {
                    let arguments: [u64; 8] = frame[..8].try_into()
                        .map_err(|_| rejected("Mul256 arguments"))?;
                    if frame.as_slice() != crate::programs::mul256::frame(arguments) {
                        return Err(rejected("full integer product"));
                    }
                    continue;
                }
                Relation::Keccak => {
                    let input: [u64; 25] = frame[25..50]
                        .try_into()
                        .map_err(|_| rejected("Keccak input"))?;
                    if frame.as_slice() != zoltraak_witness_runtime::keccak_f_frame(input) {
                        return Err(rejected("Keccak permutation"));
                    }
                    continue;
                }
            };
            if let Some(layer) = boolean {
                for ((a, b), c) in layer.left.iter().zip(&layer.right).zip(&layer.add) {
                    if (bit(a, frame) & bit(b, frame)) != bit(c, frame) {
                        return Err(rejected("Boolean circuit equation"));
                    }
                }
            }
            for [a, b, c] in native {
                if field(a, frame, prefix) * field(b, frame, prefix) + field(c, frame, prefix)
                    != E::new(0, 0)
                {
                    return Err(rejected("native circuit equation"));
                }
            }
        }
    }
    Ok(())
}
