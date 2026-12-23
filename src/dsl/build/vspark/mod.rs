//! W-to-image maps. Tuple boundaries and logical lane widths remain in
//! the component metadata. The maps operate on the finalized physical layout.
use super::{BuiltComponent, BuiltProgram, Image};
use crate::{
    Error, Result,
    vspark::{AffineMap, Dictionary},
};

pub mod export;
mod hierarchy;
mod lower;
mod subdivide;

pub(super) use lower::{Transform, map_images};

enum Mode {
    Flat,
    Scoped,
    Recursive(std::collections::HashSet<crate::vspark::MatrixId>),
}

pub struct ProgramMatrices {
    pub dictionary: Dictionary,
    pub components: Vec<ComponentMatrices>,
}

pub struct ComponentMatrices {
    pub custom: Option<super::CustomComponent>,
    pub witness_bits: usize,
    pub boolean: [AffineMap; 3],
    pub field: [AffineMap; 3],
    pub left: AffineMap,
    pub right: AffineMap,
}

pub const IMAGES: [Image; 8] = [
    Image::Boolean(0),
    Image::Boolean(1),
    Image::Boolean(2),
    Image::Field(0),
    Image::Field(1),
    Image::Field(2),
    Image::Left,
    Image::Right,
];

impl ComponentMatrices {
    fn new(
        custom: Option<super::CustomComponent>,
        witness_bits: usize,
        [a, b, c, d, e, f, left, right]: [AffineMap; 8],
    ) -> Self {
        Self {
            custom,
            witness_bits,
            boolean: [a, b, c],
            field: [d, e, f],
            left,
            right,
        }
    }

    pub fn map(&self, image: Image) -> &AffineMap {
        match image {
            Image::Boolean(i) => &self.boolean[i],
            Image::Field(i) => &self.field[i],
            Image::Left => &self.left,
            Image::Right => &self.right,
        }
    }
}

impl BuiltProgram {
    /// Call after installing the native affine extraction.
    pub fn lower_vspark(&self) -> ProgramMatrices {
        self.checked_recursive(|_, _, _, _| {})
            .expect("invalid recursive V-SPARK")
    }

    /// Reference baseline with identical physical offsets and no nested placements.
    pub fn lower_vspark_flat(&self) -> ProgramMatrices {
        self.lower(Mode::Flat, |_, _, _, _| {})
            .expect("invalid flat V-SPARK")
    }

    /// Reference baseline that groups only at explicit helper boundaries.
    pub fn lower_vspark_scoped(&self) -> ProgramMatrices {
        self.lower(Mode::Scoped, |_, _, _, _| {})
            .expect("invalid scoped V-SPARK")
    }

    // A verifier key also needs the naive entries for the program ID. Emit
    // those from the same sparse images used to check the completed graph.
    pub(super) fn checked_recursive(
        &self,
        emit: impl FnMut(usize, &BuiltComponent, Image, &Transform),
    ) -> Result<ProgramMatrices> {
        self.lower(Mode::Recursive(Default::default()), emit)
    }

    fn lower(
        &self,
        mut mode: Mode,
        emit: impl FnMut(usize, &BuiltComponent, Image, &Transform),
    ) -> Result<ProgramMatrices> {
        let mut dictionary = Dictionary::default();
        let components = self
            .components
            .iter()
            .map(|c| lower::component(c, &mut dictionary, &mut mode))
            .collect();
        let program = ProgramMatrices {
            dictionary,
            components,
        };
        let program = match mode {
            Mode::Recursive(boundaries) => program.inline_single_use(boundaries),
            _ => program,
        };
        self.sparse_images(Some(&program), emit)?;
        Ok(program)
    }

    pub(super) fn sparse_images(
        &self,
        check: Option<&ProgramMatrices>,
        mut emit: impl FnMut(usize, &BuiltComponent, Image, &Transform),
    ) -> Result<()> {
        for (id, c) in self.components.iter().enumerate() {
            let checks = map_images(c, |image, sparse| {
                emit(id, c, image, &sparse);
                if let Some(maps) = check {
                    let size = (c.image_layout(image).bits, c.witness.bits);
                    if !sparse.matches(&maps.dictionary, maps.components[id].map(image), size) {
                        return Err(Error::Description(format!(
                            "V-SPARK differs from sparse component {id} image {image:?}"
                        )));
                    }
                }
                Ok(())
            });
            for check in checks {
                check?;
            }
        }
        Ok(())
    }
}

impl ProgramMatrices {
    pub fn evaluate(&self, id: usize, image: Image, witness: &[u64]) -> Vec<u64> {
        self.dictionary
            .evaluate_affine(self.components[id].map(image), witness)
    }
}

#[cfg(test)]
mod tests;
