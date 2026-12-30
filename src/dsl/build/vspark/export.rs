//! Static declarations use dictionary indices, never process-local handles.
use super::{ComponentMatrices, Dictionary, IMAGES, ProgramMatrices};
use crate::dsl::build::GeneratedCrates;
use crate::vspark::{Matrix, Term};
use std::{
    collections::HashMap,
    fmt::Write,
    mem::{size_of, size_of_val},
};

pub enum Definition {
    Binary {
        rows: usize,
        cols: usize,
        entries: &'static [u16],
    },
    MulPower(u32),
    /// Each placement is (source bit, target bit, child index).
    Sum {
        rows: usize,
        cols: usize,
        terms: &'static [(usize, usize, usize)],
    },
}

pub struct Component {
    pub custom: Option<super::super::CustomComponent>,
    pub witness_bits: usize,
    /// (matrix index, packed constant) in IMAGES order.
    pub maps: [(usize, &'static [u64]); 8],
}

pub struct StaticProgram {
    pub definitions: &'static [Definition],
    pub components: &'static [Component],
}

#[derive(Clone, Default, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "generated-vspark", derive(serde::Deserialize))]
pub struct Stats {
    pub binary: usize,
    pub binary_bytes: usize,
    pub mul_power: usize,
    pub sums: usize,
    pub placements: usize,
    /// Maximum number of nested sums. Leaves have depth zero.
    pub depth: usize,
    pub dictionary_bytes: usize,
    pub total_bytes: usize,
}

impl StaticProgram {
    /// Size of the static declarations plus their slice payloads. Counts each
    /// declared slice once, before any compiler pooling of identical literals.
    pub fn stats(&self) -> Stats {
        let mut s = Stats {
            dictionary_bytes: size_of_val(self.definitions),
            ..Default::default()
        };
        let mut depths = Vec::with_capacity(self.definitions.len());
        for def in self.definitions {
            let mut depth = 0;
            match def {
                Definition::Binary { entries, .. } => {
                    s.binary += 1;
                    s.binary_bytes += size_of_val(*entries);
                    s.dictionary_bytes += size_of_val(*entries);
                }
                Definition::MulPower(_) => s.mul_power += 1,
                Definition::Sum { terms, .. } => {
                    depth = terms.iter().map(|t| depths[t.2] + 1).max().unwrap_or(0);
                    s.sums += 1;
                    s.placements += terms.len();
                    s.dictionary_bytes += size_of_val(*terms);
                }
            }
            depths.push(depth);
            s.depth = s.depth.max(depth);
        }
        s.total_bytes = size_of_val(self) + s.dictionary_bytes + size_of_val(self.components);
        for c in self.components {
            for (_, constant) in c.maps {
                s.total_bytes += size_of_val(constant);
            }
        }
        s
    }

    /// Reconstruct checked dictionary handles for the reference evaluator.
    /// Neither witness generator needs to call this.
    pub fn load(&self) -> ProgramMatrices {
        let mut dictionary = Dictionary::default();
        let mut ids = Vec::with_capacity(self.definitions.len());
        for def in self.definitions {
            let matrix = match *def {
                Definition::Binary {
                    rows,
                    cols,
                    entries,
                } => Matrix::Binary {
                    rows,
                    cols,
                    entries: entries.into(),
                },
                Definition::MulPower(k) => Matrix::MulPower(k),
                Definition::Sum { rows, cols, terms } => Matrix::Sum {
                    rows,
                    cols,
                    terms: terms
                        .iter()
                        .map(|&(source, target, id)| Term {
                            source,
                            target,
                            matrix: ids[id],
                        })
                        .collect(),
                },
            };
            ids.push(dictionary.intern(matrix));
        }
        let components = self
            .components
            .iter()
            .map(|c| {
                ComponentMatrices::new(
                    c.custom,
                    c.witness_bits,
                    c.maps.map(|(id, constant)| {
                        let matrix = ids[id];
                        assert_eq!(dictionary.get(matrix).dimensions().1, c.witness_bits);
                        dictionary.affine(matrix, constant.to_vec())
                    }),
                )
            })
            .collect();
        ProgramMatrices {
            dictionary,
            components,
        }
    }
}

impl ProgramMatrices {
    /// Estimate the same static representation for alternative lowering modes.
    pub fn stats(&self) -> Stats {
        let mut depths = HashMap::new();
        let mut s = Stats::default();
        for (id, matrix) in self.dictionary.entries() {
            s.dictionary_bytes += size_of::<Definition>();
            let mut depth = 0;
            match matrix {
                Matrix::Binary { entries, .. } => {
                    s.binary += 1;
                    s.binary_bytes += size_of_val(&**entries);
                    s.dictionary_bytes += size_of_val(&**entries);
                }
                Matrix::MulPower(_) => s.mul_power += 1,
                Matrix::Sum { terms, .. } => {
                    s.sums += 1;
                    depth = terms
                        .iter()
                        .map(|t| depths[&t.matrix] + 1)
                        .max()
                        .unwrap_or(0);
                    s.placements += terms.len();
                    s.dictionary_bytes += terms.len() * size_of::<(usize, usize, usize)>();
                }
            }
            depths.insert(id, depth);
            s.depth = s.depth.max(depth);
        }
        s.total_bytes = size_of::<StaticProgram>()
            + s.dictionary_bytes
            + self.components.len() * size_of::<Component>();
        for c in &self.components {
            for image in IMAGES {
                s.total_bytes += size_of_val(c.map(image).constant());
            }
        }
        s
    }
}

impl super::BuiltProgram {
    pub fn emit_vspark(&self) -> String {
        self.emit_vspark_crates().inline()
    }

    pub fn emit_vspark_crates(&self) -> GeneratedCrates {
        let mut crates = GeneratedCrates::default();
        let program = self.lower_vspark();
        let mut out = String::from(
            "//! V-SPARK maps generated by cargo xtask codegen.\nuse rcs::dsl::build::vspark::export::{Definition::*, StaticProgram};\npub static PROGRAM: StaticProgram = StaticProgram { definitions: &[\n",
        );
        for (i, (_, m)) in program.dictionary.entries().enumerate() {
            writeln!(out, "// Matrix {i}").unwrap();
            match m {
                Matrix::Binary {
                    rows,
                    cols,
                    entries,
                } => {
                    writeln!(
                        out,
                        "Binary {{ rows: {rows}, cols: {cols}, entries: &{entries:?} }},"
                    )
                }
                Matrix::MulPower(k) => writeln!(out, "MulPower({k}),"),
                Matrix::Sum { rows, cols, terms } => {
                    let terms: Vec<_> = terms
                        .iter()
                        .map(|t| (t.source, t.target, program.dictionary.index(t.matrix)))
                        .collect();
                    writeln!(
                        out,
                        "Sum {{ rows: {rows}, cols: {cols}, terms: &{terms:?} }},"
                    )
                }
            }
            .unwrap();
        }
        out.push_str("], components: &[\n");
        for (index, (name, c)) in self.symbols.iter().zip(&program.components).enumerate() {
            let module = self.unit_name("vspark", index);
            let item = format!("component{}", self.path_name(index));
            // Global dictionary numbering belongs to the parent. An unrelated
            // insertion must not invalidate every downstream component.
            let ids = IMAGES.map(|image| program.dictionary.index(c.map(image).matrix()));
            writeln!(out, "{module}::{item}({ids:?}),").unwrap();
            let unit = crates.children.entry(module).or_default();
            if unit.source.is_empty() {
                unit.source
                    .push_str("use rcs::dsl::build::vspark::export::Component;\n");
            }
            let mut out = String::new();
            writeln!(out, "pub const fn {item}(ids: [usize; 8]) -> Component {{").unwrap();
            writeln!(
                out,
                "// {name}\nComponent {{ custom: {}, witness_bits: {}, maps: [",
                super::super::custom::declaration(c.custom),
                c.witness_bits
            )
            .unwrap();
            for (i, image) in IMAGES.into_iter().enumerate() {
                let map = c.map(image);
                writeln!(out, "    (ids[{i}], &{:?}), // {image:?}", map.constant()).unwrap();
            }
            out.push_str("]} }\n");
            unit.source.push_str(&out);
        }
        out.push_str("] };\n");
        crates.parent = out;
        crates
    }
}
