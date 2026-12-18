//! Fixed-key construction audit for the unmodified historical Rust tail.
//! The Lean-netlist overlay installs actual zero constraints; this check does
//! not replace those constraints with a runtime fork or count flag.
use crate::description::WordSource;
use crate::{Program, Error, ErrorPath, ErrorType, Result};
use serde::Serialize;

pub const ORIGINAL_LEAN_COMPONENTS:usize=855;
pub const ORIGINAL_COMPONENTS:usize=897;
pub const ECRECOVER_COMPONENT:usize=897;

fn invalid(reason:impl Into<String>) -> Error {
    Error::new(ErrorPath::ComponentCheck,ErrorType::ProofRejected,reason.into())
}
fn excludes(word:&WordSource,value:u64) -> bool {
    (0..64).any(|bit| {let expression=word.bit(bit);
        expression.terms.is_empty() && expression.constant != (value>>bit&1!=0)})
}

#[derive(Serialize)]
pub struct RustTailAudit {
    pub original_components:usize,
    pub unchanged_rust_components:usize,
    pub checked_ports:usize,
    pub appended_ecrecover_component:usize,
    pub original_rust_names:Vec<String>,
}

/// A fixed differing bit must exclude every newly constrained protocol on
/// each unchanged Rust port. Dynamic or ambiguous tags fail closed. Namespace22
/// is also excluded from any possible history-tag1 port. Run before admitting
/// the restricted profile key, not as an execution-time witness permission.
pub fn audit_rust_tail(source:&Program,names:&[String]) -> Result<RustTailAudit> {
    if source.components.len()!=898 || names.len()!=898 || names[ECRECOVER_COMPONENT]!=super::ecrecover::SUCCESS_COMPONENT {
        return Err(invalid("restricted profile must preserve 897 components and append one worker"));
    }
    let mut checked=0;
    for id in ORIGINAL_LEAN_COMPONENTS..ORIGINAL_COMPONENTS {
        for port in source.components[id].left.iter().chain(&source.components[id].right) {
            let first=port.first().ok_or_else(||invalid("empty Rust protocol port"))?;
            if [2,28,30,31,89,91].iter().any(|&tag|!excludes(first,tag)) {
                return Err(invalid(format!("unchanged Rust component {id} can access a restricted control/root path")));
            }
            if !excludes(first,1) && port.get(1).is_none_or(|space|!excludes(space,22)) {
                return Err(invalid(format!("unchanged Rust component {id} can access lifecycle 22")));
            }
            checked+=1;
        }
    }
    Ok(RustTailAudit {original_components:ORIGINAL_COMPONENTS,unchanged_rust_components:42,
        checked_ports:checked,appended_ecrecover_component:ECRECOVER_COMPONENT,
        original_rust_names:names[ORIGINAL_LEAN_COMPONENTS..ORIGINAL_COMPONENTS].to_vec()})
}
