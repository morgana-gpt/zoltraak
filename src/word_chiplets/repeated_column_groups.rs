//! Optional, description-bounded ADD grouping; every refusal uses row streaming.
use crate::description::FieldAffine;
use crate::word_chiplets::{bit_bridge::WordFunctional, factored::ImageTerm};
use crate::E;

/// Optimization budget only. Exceeding it never changes program admission,
/// proof format or transcript: the caller retains the original row stream.
pub(super) const MAX_TERMS: usize = 4096;

pub(super) struct Group {
    pub functional: WordFunctional,
    pub scale: E,
    pub columns: Vec<u32>,
}
pub(super) struct Plan {
    pub groups: Vec<Group>,
    pub original_functions: usize,
    pub original_scatter_columns: usize,
    pub scatter_columns: usize,
    /// Owned vector/functional payload, not allocator overhead or process RSS.
    pub payload_bytes: usize,
}

pub(super) fn prepare(rows: &[FieldAffine], ports: &[Vec<&ImageTerm>]) -> Option<Plan> {
    if rows.len() != 5 || ports.len() != 5 {
        return None;
    }
    let original_functions = rows.iter().filter(|row| !row.terms.is_empty()).count();
    if original_functions < 2 {
        return None;
    }
    let nonzeros = rows
        .iter()
        .try_fold(0usize, |n, row| n.checked_add(row.terms.len()))?;
    if nonzeros > MAX_TERMS
        || rows
            .iter()
            .flat_map(|row| &row.terms)
            .any(|(_, k)| *k != [1, 0])
        || rows
            .iter()
            .any(|row| row.terms.windows(2).any(|pair| pair[0].0 >= pair[1].0))
    {
        return None;
    }
    let mut functionals: Vec<&WordFunctional> = Vec::with_capacity(5);
    let mut common_scale = None;
    for port in ports {
        let [term] = port.as_slice() else {
            return None;
        };
        let ImageTerm::Additive {
            scale, functional, ..
        } = term
        else {
            return None;
        };
        if let Some(previous) = common_scale {
            if previous != *scale {
                return None;
            }
        } else {
            common_scale = Some(*scale);
        }
        if let Some(first) = functionals.first() {
            if !WordFunctional::shares_input_kernel(first, functional) {
                return None;
            }
        }
        functionals.push(functional);
    }
    let scale = common_scale?;
    let mut signatures = Vec::with_capacity(nonzeros);
    for (port, row) in rows.iter().enumerate() {
        for &(column, _) in &row.terms {
            signatures.push((column, 1u8 << port));
        }
    }
    signatures.sort_unstable_by_key(|entry| entry.0);
    let signature_capacity = signatures.capacity();
    let mut live = 0usize;
    for index in 0..signatures.len() {
        let (column, signature) = signatures[index];
        if live != 0 && signatures[live - 1].0 == column {
            signatures[live - 1].1 ^= signature;
        } else {
            signatures[live] = (column, signature);
            live += 1;
        }
    }
    signatures.truncate(live);
    let mut destinations: [Vec<u32>; 32] = std::array::from_fn(|_| Vec::new());
    for &(column, signature) in &signatures {
        if signature != 0 {
            destinations[usize::from(signature)].push(column);
        }
    }
    let generated_functions = destinations
        .iter()
        .filter(|columns| !columns.is_empty())
        .count();
    // Strictly reduce actual weight functions, not merely the number of
    // scatter operations. Otherwise fanout can make this optimization slower.
    if generated_functions >= original_functions {
        return None;
    }
    let mut groups = Vec::with_capacity(generated_functions);
    for (signature, columns) in destinations.into_iter().enumerate() {
        if columns.is_empty() {
            continue;
        }
        let first = signature.trailing_zeros() as usize;
        let mut functional = (*functionals[first]).clone();
        for port in first + 1..5 {
            if signature & (1 << port) != 0 {
                functional = functional.try_add_inputs(functionals[port])?;
            }
        }
        groups.push(Group {
            functional,
            scale,
            columns,
        });
    }
    let scatter_columns = groups.iter().map(|group| group.columns.len()).sum();
    let payload_bytes = signature_capacity * std::mem::size_of::<(u32, u8)>()
        + groups.capacity() * std::mem::size_of::<Group>()
        + groups
            .iter()
            .map(|group| {
                group.columns.capacity() * std::mem::size_of::<u32>()
                    + group.functional.point().len() * std::mem::size_of::<E>()
            })
            .sum::<usize>();
    Some(Plan {
        groups,
        original_functions,
        original_scatter_columns: nonzeros,
        scatter_columns,
        payload_bytes,
    })
}
