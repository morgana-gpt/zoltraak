//! Lower finalized affine maps to the verifier's sparse tensor.
use super::{BuiltComponent, BuiltProgram, CustomComponent, Image, TargetUN, vspark};
use crate::verifier::{Channel, Component, ComponentStats, Entry, Profile, Program};
use crate::{Error, Result};
use std::collections::BTreeMap;

fn tuple_bits(tuple: &[TargetUN]) -> usize {
    tuple.iter().map(|t| t.location.bits).sum()
}

fn axis_bits(size: usize) -> u8 {
    leanvm_verifier::multilinear::log2_ceil(size as u64) as u8
}

fn index(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::Description("DSL tensor dimension exceeds u32".into()))
}

impl BuiltProgram {
    /// Only the physical dimensions and component metadata enter a recursive
    /// key's fixed point. Materialize the linear map once, after convergence.
    pub(crate) fn layout(&self, profile: Profile) -> Result<Program> {
        let tuple_words = self
            .components
            .iter()
            .flat_map(|c| &c.permutation)
            .flat_map(|s| &s.tuples)
            .map(|tuple| tuple_bits(tuple).div_ceil(64))
            .max()
            .unwrap_or(1)
            .max(
                self.components
                    .iter()
                    .filter(|c| c.custom.is_some())
                    .map(|c| 2 + c.frame_words())
                    .max()
                    .unwrap_or(1),
            );
        let mut program = Program {
            profile,
            // Reserve the six local coordinates of a packed word on both axes.
            input_bits: 6,
            output_bits: 6,
            tuple_words: index(tuple_words)?,
            components: Vec::with_capacity(self.components.len()),
            tensor: Vec::new(),
        };
        let word_bits = axis_bits(tuple_words);
        for c in &self.components {
            if let Some(kind) = c.custom {
                let keccak = kind == CustomComponent::Keccak;
                program.input_bits = program.input_bits.max(if keccak { 13 } else { 10 });
                program.output_bits = program.output_bits.max(word_bits);
                program.components.push(Component {
                    keccak,
                    mul256: kind == CustomComponent::Mul256,
                    slots: [0, 1],
                });
                continue;
            }
            let [left, right] = c.permutation.each_ref().map(|s| s.tuples.len());
            program.input_bits = program.input_bits.max(axis_bits(c.witness.bits));
            program.output_bits = program
                .output_bits
                .max(axis_bits(c.boolean.layout.bits))
                .max(axis_bits(c.field.layout.bits / 128))
                .max(axis_bits(left.max(right)) + word_bits);
            // Field operands are linear combinations of the same witness bits.
            program.components.push(Component {
                keccak: false,
                mul256: false,
                slots: [index(left)?, index(right)?],
            });
        }
        // Validate the axis bounds before narrowing any row or column to u32.
        program.validate()?;
        Ok(program)
    }

    /// Call after installing affine extraction. Registry order fixes component
    /// IDs. The execution root and WG1 outputs do not create public tuples.
    pub fn lower_sparse(&self, profile: Profile) -> Result<Program> {
        let mut program = self.sparse_layout(profile)?;
        self.sparse_images(None, tensor_writer(&mut program))?;
        program.validate()?;
        Ok(program)
    }

    pub(crate) fn lower_key(
        &self,
        profile: Profile,
    ) -> Result<(Program, vspark::ProgramMatrices, Vec<ComponentStats>)> {
        let mut program = self.sparse_layout(profile)?;
        let mut sizes: Vec<_> = self
            .components
            .iter()
            .zip(&self.symbols)
            .map(|(c, &name)| {
                // Witness slots are independent variables, including a slot
                // unused by all gates. Only the final allocation tail is padding.
                let witness_bits = c
                    .witnesses()
                    .flat_map(|w| c.witness.parts(w.location))
                    .map(|p| p.offset + p.bits)
                    .max()
                    .unwrap_or(0);
                ComponentStats {
                    name,
                    witness_bits,
                    ..Default::default()
                }
            })
            .collect();
        let maps = {
            let mut emit = tensor_writer(&mut program);
            self.checked_recursive(|id, c, image, map| {
                let row = &mut sizes[id];
                match image {
                    Image::Boolean(_) => {
                        row.boolean_targets = row
                            .boolean_targets
                            .max(map.live_bits(0, c.boolean.layout.bits))
                    }
                    Image::Field(_) => {
                        row.field_targets = row
                            .field_targets
                            .max(map.live_bits(0, c.field.layout.bits).div_ceil(128))
                    }
                    Image::Left | Image::Right => {
                        for (start, bits) in c.tuple_ranges(image) {
                            row.io_bits += map.live_bits(start, bits);
                        }
                    }
                }
                if cfg!(feature = "prover") {
                    emit(id, c, image, map);
                }
            })?
        };
        program.validate()?;
        Ok((program, maps, sizes))
    }

    fn sparse_layout(&self, profile: Profile) -> Result<Program> {
        if let Some(d) = self
            .binary_definitions()
            .iter()
            .find(|d| d.extracted.get().is_none())
        {
            return Err(Error::Description(format!(
                "missing affine extraction for {}",
                d.native.path
            )));
        }
        index(self.components.len())?;
        self.layout(profile)
    }
}

fn tensor_writer(
    program: &mut Program,
) -> impl FnMut(usize, &BuiltComponent, Image, &vspark::Transform) {
    let word_bits = axis_bits(program.tuple_words as usize);
    move |id, c, image, map| {
        if c.custom.is_some() {
            return;
        }
        let channel = match image {
            Image::Boolean(i) => [Channel::BitA, Channel::BitB, Channel::BitC][i],
            Image::Field(i) => [Channel::A, Channel::B, Channel::C][i],
            Image::Left => Channel::Left,
            Image::Right => Channel::Right,
        };
        emit_image(c, image, map, word_bits, |row, column, coefficient| {
            program.tensor.push(Entry {
                channel,
                row: row as u32,
                column: column.map(|i| i as u32),
                component: id as u32,
                coefficient,
            });
        });
    }
}

impl BuiltComponent {
    // WG2 concatenates tuples bit-tight. Each verifier slot independently
    // zero-extends the high end, including the last partial word.
    pub(crate) fn tuple_ranges(&self, image: Image) -> impl Iterator<Item = (usize, usize)> + '_ {
        let side = &self.permutation[usize::from(image == Image::Right)];
        side.tuples
            .iter()
            .map(|tuple| (side.layout.offset(tuple[0].location), tuple_bits(tuple)))
    }
}

fn emit_image(
    c: &BuiltComponent,
    image: Image,
    map: &vspark::Transform,
    word_bits: u8,
    mut emit: impl FnMut(usize, Option<usize>, [u64; 2]),
) {
    // Combine both limbs of a field coefficient, or the fragments of a
    // tuple word straddling two physical words. None is the affine constant.
    let mut row = |row, start, bits| {
        let mut terms = BTreeMap::new();
        map.visit_words(start, bits, |limb, column, value| {
            terms.entry(column).or_insert([0; 2])[limb] ^= value;
        });
        for (column, coefficient) in terms {
            emit(row, column, coefficient);
        }
    };
    match image {
        Image::Boolean(_) => {
            map.visit_words(0, c.boolean.layout.bits, |word, column, mut bits| {
                while bits != 0 {
                    emit(64 * word + bits.trailing_zeros() as usize, column, [1, 0]);
                    bits &= bits - 1;
                }
            });
        }
        Image::Field(_) => {
            for i in 0..c.field.layout.bits / 128 {
                row(i, i * 128, 128);
            }
        }
        Image::Left | Image::Right => {
            for (slot, (start, bits)) in c.tuple_ranges(image).enumerate() {
                for i in 0..bits.div_ceil(64) {
                    row(
                        (slot << word_bits) + i,
                        start + 64 * i,
                        (bits - 64 * i).min(64),
                    );
                }
            }
        }
    }
}
