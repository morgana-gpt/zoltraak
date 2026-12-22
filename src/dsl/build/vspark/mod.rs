//! W-to-image maps. Tuple boundaries and logical lane widths remain in
//! the component metadata. The maps operate on the finalized physical layout.
use super::{BuiltProgram, Image};
use crate::vspark::{AffineMap, Dictionary};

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
        self.lower(Mode::Recursive(Default::default()))
    }

    /// Reference baseline with identical physical offsets and no nested placements.
    pub fn lower_vspark_flat(&self) -> ProgramMatrices {
        self.lower(Mode::Flat)
    }

    /// Reference baseline that groups only at explicit helper boundaries.
    pub fn lower_vspark_scoped(&self) -> ProgramMatrices {
        self.lower(Mode::Scoped)
    }

    fn lower(&self, mut mode: Mode) -> ProgramMatrices {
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
        match mode {
            Mode::Recursive(boundaries) => program.inline_single_use(boundaries),
            _ => program,
        }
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
