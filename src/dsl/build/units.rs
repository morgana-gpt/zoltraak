//! A parent dispatcher or table and the independently compilable units it uses.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct GeneratedCrates {
    pub parent: String,
    pub children: BTreeMap<String, GeneratedUnit>,
}

#[derive(Default)]
pub struct GeneratedUnit {
    pub source: String,
    pub kernels: BTreeSet<String>,
    pub libraries: BTreeSet<String>,
}

impl GeneratedCrates {
    pub(super) fn insert(&mut self, name: String, unit: GeneratedUnit) {
        assert!(
            self.children.insert(name.clone(), unit).is_none(),
            "duplicate generated unit {name}"
        );
    }

    /// The standalone test/embedding API uses the same bodies as Cargo packages.
    pub(super) fn inline(self) -> String {
        use std::fmt::Write;
        let mut out = self.parent;
        for (name, unit) in self.children {
            writeln!(out, "\n#[allow(non_snake_case)] pub mod {name} {{").unwrap();
            for kernel in unit.kernels {
                writeln!(out, "use ::affine_kernels::{kernel};").unwrap();
            }
            out.push_str(&unit.source);
            out.push_str("\n}\n");
        }
        out
    }
}

// Cargo crate names must also be Rust identifiers. Escape separators and
// non-identifier bytes independently so a::b and a_b remain distinct.
pub(super) fn symbol(path: &str) -> String {
    path.split("::")
        .map(|segment| {
            let mut result = String::new();
            for (i, b) in segment.bytes().enumerate() {
                // Reserve double underscores for path boundaries and _z for escapes.
                let plain_separator = b == b'_'
                    && i != 0
                    && !matches!(segment.as_bytes().get(i + 1), None | Some(b'_' | b'z'));
                if b.is_ascii_alphanumeric() || plain_separator {
                    result.push(b as char);
                } else {
                    result.push_str(&format!("_z{b:02x}"));
                }
            }
            result
        })
        .collect::<Vec<_>>()
        .join("__")
}

impl BuiltProgram {
    pub(super) fn unit_name(&self, kind: &str, index: usize) -> String {
        format!("{kind}_{}", symbol(self.symbols[index]))
    }

    pub(super) fn path_name(&self, index: usize) -> String {
        let mut path = String::new();
        for decision in &self.components[index].decisions {
            path.push(if decision.taken { '1' } else { '0' });
        }
        if path.is_empty() {
            String::new()
        } else {
            format!("_path_{path}")
        }
    }
}

impl affine::BinaryDefinition {
    pub(super) fn kernel_name(&self) -> (String, String) {
        use std::fmt::Write;
        let f = &self.native;
        let mut name = String::from("apply");
        for bits in &self.input_bits {
            write!(name, "_u{bits}").unwrap();
        }
        for arg in &f.arguments {
            if let affine::Argument::Constant { value, .. } = arg {
                write!(name, "_c{}", symbol(value)).unwrap();
            }
        }
        // Stable non-protocol suffix disambiguates type shapes and const generics.
        // emit_kernel_crates checks every collision against the full signature.
        let signature = format!("{f:?}/{:?}/{:?}", self.input_bits, self.output_bits);
        let hash = signature.bytes().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        write!(name, "_{hash:016x}").unwrap();
        (format!("kernel_{}", symbol(f.path)), name)
    }
}

#[test]
fn paths_are_unambiguous() {
    let paths = [
        "a::b", "a_b", "a__b", "a_::b", "a::_b", "a_z5f_b", "a-::b", "a_z2d::b",
    ];
    assert_eq!(
        paths.map(symbol).into_iter().collect::<BTreeSet<_>>().len(),
        paths.len()
    );
}
