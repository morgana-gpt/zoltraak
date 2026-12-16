//! Human-readable opcode aliases for the physical component catalogue.
//! Several rows may describe one matrix; its ID and costs remain the same.

use serde::{Deserialize, de::IgnoredAny};
use std::collections::BTreeSet;

/// Read only catalogue metadata; skip the large gate lists without allocating them.
#[derive(Deserialize)]
struct CircuitUsage {
    name: String,
    #[serde(default)]
    sends: Vec<IgnoredAny>,
    #[serde(default)]
    receives: Vec<IgnoredAny>,
    #[serde(default)]
    calls: Vec<CallTarget>,
}

#[derive(Deserialize)]
struct CallTarget {
    callee: String,
}

/// Uncalled pure Lean exports are standalone catalogue helpers. A component
/// with resource/control ports remains in the review regardless of named calls.
/// Rust/backend definitions are retained: they also have internal DSL calls.
pub fn unused_pure_helpers(json: &str) -> Result<BTreeSet<usize>, serde_json::Error> {
    let circuits: Vec<CircuitUsage> = serde_json::from_str(json)?;
    let callees: BTreeSet<_> = circuits
        .iter()
        .flat_map(|circuit| circuit.calls.iter().map(|call| call.callee.as_str()))
        .collect();
    Ok(circuits
        .iter()
        .enumerate()
        .filter(|(_, circuit)| {
            circuit.sends.is_empty()
                && circuit.receives.is_empty()
                && !callees.contains(circuit.name.as_str())
        })
        .map(|(id, _)| id)
        .collect())
}

pub struct CatalogueName<'a> {
    pub kind: &'static str,
    pub name: &'a str,
    pub mnemonic: String,
    pub opcode_hex: String,
}

fn identity(text: &str) -> Result<(&str, u8, &str), String> {
    let (mnemonic, tail) = text
        .split_once("_0x")
        .ok_or_else(|| format!("missing opcode identity in {text}"))?;
    let hex = tail
        .get(..2)
        .ok_or_else(|| format!("missing opcode byte in {text}"))?;
    let opcode = u8::from_str_radix(hex, 16).map_err(|error| error.to_string())?;
    let rest = &tail[2..];
    let suffix = if rest.is_empty() {
        ""
    } else {
        rest.strip_prefix('_')
            .ok_or_else(|| format!("invalid opcode suffix in {text}"))?
    };
    Ok((mnemonic, opcode, suffix))
}

pub fn expand(name: &str) -> Result<Vec<CatalogueName<'_>>, String> {
    let (kind, body, family) = if let Some(body) = name.strip_prefix("opcode_family_") {
        ("opcode", body, true)
    } else if let Some(body) = name.strip_prefix("opcode_") {
        ("opcode", body, false)
    } else if let Some(body) = name.strip_prefix("helper_") {
        ("helper", body, false)
    } else {
        return Ok(vec![CatalogueName {
            kind: "service",
            name,
            mnemonic: String::new(),
            opcode_hex: String::new(),
        }]);
    };
    let row = |mnemonic: String, opcode: u8, suffix| CatalogueName {
        kind,
        name: suffix,
        mnemonic,
        opcode_hex: format!("0x{opcode:02X}"),
    };
    if family && let Some((first, last)) = body.split_once("_to_") {
        let (first_mnemonic, first_byte, first_suffix) = identity(first)?;
        let (last_mnemonic, last_byte, suffix) = identity(last)?;
        let (prefix, first_number) = match (first_mnemonic, last_mnemonic, first_byte, last_byte) {
            ("PUSH1", "PUSH32", 0x60, 0x7f) => ("PUSH", 1),
            ("DUP1", "DUP16", 0x80, 0x8f) => ("DUP", 1),
            ("SWAP1", "SWAP16", 0x90, 0x9f) => ("SWAP", 1),
            ("LOG0", "LOG4", 0xa0, 0xa4) => ("LOG", 0),
            _ => return Err(format!("unknown opcode range in {name}")),
        };
        if !first_suffix.is_empty() {
            return Err(format!("unexpected first range suffix in {name}"));
        }
        return Ok((first_byte..=last_byte)
            .map(|byte| {
                row(
                    format!("{prefix}{}", byte - first_byte + first_number),
                    byte,
                    suffix,
                )
            })
            .collect());
    }
    let identities: Vec<_> = if family {
        body.split("__").collect()
    } else {
        vec![body]
    };
    let mut opcodes = Vec::new();
    let mut suffix = "";
    for (index, part) in identities.iter().enumerate() {
        let (mnemonic, byte, rest) = identity(part)?;
        if index + 1 == identities.len() {
            suffix = rest;
        } else if !rest.is_empty() {
            return Err(format!("unexpected family member suffix in {name}"));
        }
        opcodes.push((mnemonic, byte));
    }
    Ok(opcodes
        .into_iter()
        .map(|(mnemonic, byte)| row(mnemonic.to_owned(), byte, suffix))
        .collect())
}
