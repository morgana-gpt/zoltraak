//! Specialize once per signature. The probe and the witness call the same
//! fixed-size function with the same limb layout.
use super::*;
use affine::{Argument, BinaryDefinition, Shape};
use std::fmt::Write;

impl BuiltProgram {
    pub fn binary_definitions(&self) -> Vec<&BinaryDefinition> {
        let mut seen = std::collections::HashSet::new();
        self.components
            .iter()
            .flat_map(BuiltComponent::definitions)
            .filter_map(|d| match d.as_ref() {
                AffineDefinition::Binary(b) if seen.insert(Arc::as_ptr(d)) => Some(b),
                _ => None,
            })
            .collect()
    }

    /// WGC returns only the extracted terms, so the DSL runs exactly once.
    pub fn install_extraction(&self, bytes: &[u8]) -> crate::Result<()> {
        use crate::Error::Description;
        let outputs: Vec<Vec<affine::Output>> = serde_json::from_slice(bytes)?;
        let defs = self.binary_definitions();
        // Check the entire layout before populating any of the once cells.
        if outputs.len() != defs.len() {
            return Err(Description(format!(
                "expected {} affine kernels, got {}",
                defs.len(),
                outputs.len()
            )));
        }
        for (i, (d, lanes)) in defs.iter().zip(&outputs).enumerate() {
            if !lanes
                .iter()
                .map(|f| f.bits)
                .eq(d.output_bits.iter().copied())
            {
                return Err(Description(format!(
                    "affine kernel {i} has unexpected output widths"
                )));
            }
        }
        for (d, lanes) in defs.into_iter().zip(outputs) {
            d.extracted
                .set(lanes)
                .map_err(|_| Description("affine kernel already installed".into()))?;
        }
        Ok(())
    }

    pub fn emit_kernels(&self) -> String {
        self.emit_kernel_crates().inline()
    }

    pub fn emit_kernel_crates(&self) -> GeneratedCrates {
        let mut crates = GeneratedCrates::default();
        let mut names = std::collections::BTreeMap::new();
        let defs = self.binary_definitions();
        crates.parent = String::from("//! Generated native affine specializations.\n");
        let mut probes = String::from(
            "#[cfg(feature=\"extract\")]\npub fn extract() -> Result<Vec<u8>,rcs::dsl::build::AffineError> {\nuse rcs::dsl::build::affine;\n",
        );
        // A single vec![probe()?, ...] gives rustc a different partly built
        // array to clean up at every error edge. Keep one initialized Vec.
        writeln!(
            probes,
            "let mut outputs: Vec<Vec<affine::Output>>=Vec::with_capacity({});",
            defs.len()
        )
        .unwrap();
        for d in defs {
            let (module, name) = d.kernel_name();
            let unit = crates.children.entry(module.clone()).or_default();
            unit.libraries
                .insert(d.native.path.split("::").next().unwrap().into());
            let mut out = String::new();
            let f = &d.native;
            let params = d
                .input_bits
                .iter()
                .enumerate()
                .map(|(i, bits)| format!("v{i}:&[u64;{}]", bits.div_ceil(64)))
                .collect::<Vec<_>>()
                .join(",");
            let results = d
                .output_bits
                .iter()
                .map(|bits| format!("[u64;{}],", bits.div_ceil(64)))
                .collect::<String>();
            writeln!(
                out,
                "// {}\n#[inline(always)]\npub fn {name}({params})->({results}){{",
                f.path
            )
            .unwrap();
            let mut lane = 0;
            let mut bytes = vec![];
            let mut args = vec![];
            for arg in &f.arguments {
                args.push(match arg {
                    Argument::Input(s) => input(s, &mut lane),
                    Argument::Constant { ty: "bool", value } => value.clone(),
                    Argument::Constant { ty, value } => format!("{value}{ty}"),
                    Argument::OutputBuffer(n) => {
                        let name = format!("buf{}", bytes.len());
                        writeln!(out, "let mut {name}=[0u8;{}];", *n / 8).unwrap();
                        bytes.push(format!(
                            "::rcs::dsl::build::uint::from_bytes::<{}>(&{name}),",
                            n.div_ceil(64)
                        ));
                        format!("&mut {name}")
                    }
                });
            }
            let generic = if f.widths.is_empty() {
                String::new()
            } else {
                format!(
                    "::<{}>",
                    f.widths
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                )
            };
            let call = format!("::{}::native{generic}({})", f.path, args.join(", "));
            if bytes.is_empty() {
                writeln!(out, "let value={call};\n({})", result(&f.output, "value")).unwrap();
            } else {
                writeln!(out, "{call};\n({})", bytes.join("")).unwrap();
            }
            out.push_str("}\n");
            if let Some((previous, _)) = names.insert((module.clone(), name.clone()), (d, out)) {
                assert_eq!(previous.native, d.native, "kernel name collision");
                assert_eq!(previous.input_bits, d.input_bits);
                assert_eq!(previous.output_bits, d.output_bits);
            }
            let args = (0..d.input_bits.len())
                .map(|i| format!("input[{i}].as_slice().try_into().unwrap()"))
                .collect::<Vec<_>>()
                .join(",");
            let results = (0..d.output_bits.len())
                .map(|i| format!("value.{i}.to_vec(),"))
                .collect::<String>();
            writeln!(probes,"outputs.push(affine::probe({:?}, &{:?}, &{:?}, |input|{{let value={module}::{name}({args}); vec![{results}]}})?);",f.path,d.input_bits,d.output_bits).unwrap();
        }
        // Registry traversal determines probe order, but should never reorder
        // specializations in a helper package.
        for ((module, _), (_, body)) in names {
            crates
                .children
                .get_mut(&module)
                .unwrap()
                .source
                .push_str(&body);
        }
        let out = &mut crates.parent;
        out.push_str(&probes);
        out.push_str("Ok(serde_json::to_vec(&outputs).unwrap())\n}\n");
        crates
    }
}
fn input(shape: &Shape, lane: &mut usize) -> String {
    use Shape::*;
    let i = *lane;
    match shape {
        Tuple(items) => {
            return format!(
                "({},)",
                items
                    .iter()
                    .map(|s| input(s, lane))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
        Array(s, n) => {
            return format!(
                "[{}]",
                (0..*n)
                    .map(|_| input(s, lane))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
        _ => *lane += 1,
    }
    match shape {
        UInt(n) => format!("::rcs::dsl::build::U::<{n}>::from_words(*v{i})"),
        Bytes(n) => format!("&::rcs::dsl::build::uint::to_bytes::<{}>(v{i})", *n / 8),
        Scalar { ty, bits } => match bits {
            1 => format!("v{i}[0]!=0"),
            128 => format!("((v{i}[0] as u128)|((v{i}[1] as u128)<<64)) as {ty}"),
            _ => format!("v{i}[0] as {ty}"),
        },
        _ => unreachable!(),
    }
}
fn result(shape: &Shape, path: &str) -> String {
    use Shape::*;
    match shape {
        UInt(_) => format!("{path}.words(),"),
        Scalar { bits, .. } => match bits {
            128 => format!("[{path} as u64, (({path} as u128)>>64) as u64],"),
            1 => format!("[{path} as u64],"),
            _ => format!("[{path} as u{bits} as u64],"),
        },
        Tuple(items) => items
            .iter()
            .enumerate()
            .map(|(j, s)| result(s, &format!("{path}.{j}")))
            .collect(),
        Array(s, n) => (0..*n)
            .map(|j| result(s, &format!("{path}[{j}]")))
            .collect(),
        Bytes(_) => unreachable!(),
    }
}
