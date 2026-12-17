//! Public secondary tiling from component image words to dense chiplet ports.
//!
//! Each image row belongs to exactly one chiplet invocation port. The public
//! visit counts determine all offsets; the witness cannot choose routing.
use super::matrix::{ComponentMatrix, MatrixPullback};
use crate::{E, Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_CHIPLETS: usize = 64;
pub const MAX_PORTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChipletId(pub u16);

/// A public identifier and a fixed word-port arity. Semantics are registered separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    pub id: ChipletId,
    pub ports: u16,
}

/// A bounded, validated signature directory, sorted by identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registry {
    signatures: Vec<Signature>,
}

impl Registry {
    pub fn new(mut signatures: Vec<Signature>) -> Result<Self> {
        if signatures.len() > MAX_CHIPLETS {
            return Err(invalid("too many fixed chiplet kinds"));
        }
        signatures.sort_unstable_by_key(|s| s.id);
        if signatures
            .iter()
            .any(|s| s.ports == 0 || usize::from(s.ports) > MAX_PORTS)
            || signatures.windows(2).any(|pair| pair[0].id == pair[1].id)
        {
            return Err(invalid(
                "chiplet identifiers must be unique and port arities bounded/nonzero",
            ));
        }
        Ok(Self { signatures })
    }

    pub fn signatures(&self) -> &[Signature] {
        &self.signatures
    }

    fn index(&self, id: ChipletId) -> Option<usize> {
        self.signatures.binary_search_by_key(&id, |s| s.id).ok()
    }
}

/// One statically placed invocation per component visit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invocation {
    pub chiplet: ChipletId,
    /// Matrix image row for each port, in the chiplet's fixed port order.
    pub image_rows: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentImages {
    pub matrix: ComponentMatrix,
    pub invocations: Vec<Invocation>,
}

impl ComponentImages {
    pub fn validate(&self, registry: &Registry) -> Result<()> {
        self.matrix.validate()?;
        let mut used = vec![false; self.matrix.rows.len()];
        for invocation in &self.invocations {
            let index = registry
                .index(invocation.chiplet)
                .ok_or_else(|| invalid("unknown chiplet identifier"))?;
            if invocation.image_rows.len() != usize::from(registry.signatures[index].ports) {
                return Err(invalid("chiplet invocation port arity mismatch"));
            }
            for &row in &invocation.image_rows {
                let live = used
                    .get_mut(row as usize)
                    .ok_or_else(|| invalid("secondary tile image row out of bounds"))?;
                if std::mem::replace(live, true) {
                    return Err(invalid(
                        "secondary tiling must not duplicate a matrix image row",
                    ));
                }
            }
        }
        if used.iter().any(|&used| !used) {
            return Err(invalid(
                "secondary tiling must cover every matrix image row",
            ));
        }
        Ok(())
    }
}

/// A contiguous run on every port of a chiplet, induced by one local invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileRun {
    pub component: u32,
    pub invocation: u32,
    pub dense_offset: usize,
    pub instances: usize,
}

/// Every registered chiplet remains present even if its live prefix is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipletShape {
    pub signature: Signature,
    pub live_instances: usize,
    /// Smallest power of two covering the live prefix; the empty case is one zero cell.
    pub padded_instances: usize,
    pub runs: Vec<TileRun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageCell {
    pub component: u32,
    pub image_row: u32,
    pub instance: u32,
}

/// Port-major F64 data. A word remains one field element through both tilings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DenseChiplet {
    pub id: ChipletId,
    pub ports: Vec<Vec<u64>>,
}

/// A functional on dense chiplet ports; weights may be full E128 challenges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DenseWeights {
    pub id: ChipletId,
    pub ports: Vec<Vec<E>>,
}

/// Matrix-image functionals, arranged [component][image row][local visit].
pub type ImageWeights = Vec<Vec<Vec<E>>>;

/// Derived solely from a fixed program and authenticated public visit counts.
/// Borrowing the program prevents a validated layout being applied to a different matrix.
#[derive(Clone, Debug)]
pub struct SecondaryLayout<'program> {
    components: &'program [ComponentImages],
    counts: Vec<u32>,
    shapes: Vec<ChipletShape>,
}

impl<'program> SecondaryLayout<'program> {
    pub fn compile(
        registry: &Registry,
        components: &'program [ComponentImages],
        counts: &[u32],
    ) -> Result<Self> {
        if components.len() != counts.len() || components.len() > u32::MAX as usize {
            return Err(invalid("word component/count directory mismatch"));
        }
        let mut shapes: Vec<_> = registry
            .signatures
            .iter()
            .map(|&signature| ChipletShape {
                signature,
                live_instances: 0,
                padded_instances: 1,
                runs: vec![],
            })
            .collect();
        for (component, (images, &count)) in components.iter().zip(counts).enumerate() {
            images.validate(registry)?;
            if images.invocations.len() > u32::MAX as usize {
                return Err(invalid("local chiplet invocation count exceeds u32"));
            }
            for (invocation, call) in images.invocations.iter().enumerate() {
                let shape = &mut shapes[registry.index(call.chiplet).unwrap()];
                let offset = shape.live_instances;
                shape.live_instances = offset
                    .checked_add(count as usize)
                    .ok_or_else(|| invalid("secondary tiling size overflow"))?;
                if count != 0 {
                    shape.runs.push(TileRun {
                        component: component as u32,
                        invocation: invocation as u32,
                        dense_offset: offset,
                        instances: count as usize,
                    });
                }
            }
        }
        for shape in &mut shapes {
            shape.padded_instances = shape
                .live_instances
                .max(1)
                .checked_next_power_of_two()
                .ok_or_else(|| invalid("secondary tiling padding overflow"))?;
            shape
                .padded_instances
                .checked_mul(usize::from(shape.signature.ports))
                .ok_or_else(|| invalid("secondary tiling port size overflow"))?;
        }
        Ok(Self {
            components,
            counts: counts.to_vec(),
            shapes,
        })
    }

    pub fn shapes(&self) -> &[ChipletShape] {
        &self.shapes
    }

    /// The public zero-extension selector: padding has no primary image cell.
    pub fn source(
        &self,
        chiplet: ChipletId,
        port: usize,
        instance: usize,
    ) -> Result<Option<ImageCell>> {
        let shape = self
            .shapes
            .binary_search_by_key(&chiplet, |s| s.signature.id)
            .map(|index| &self.shapes[index])
            .map_err(|_| invalid("unknown chiplet identifier"))?;
        if port >= usize::from(shape.signature.ports) || instance >= shape.padded_instances {
            return Err(invalid("dense chiplet coordinate out of bounds"));
        }
        if instance >= shape.live_instances {
            return Ok(None);
        }
        let run = &shape.runs[shape
            .runs
            .partition_point(|run| run.dense_offset <= instance)
            - 1];
        let invocation =
            &self.components[run.component as usize].invocations[run.invocation as usize];
        Ok(Some(ImageCell {
            component: run.component,
            image_row: invocation.image_rows[port],
            instance: (instance - run.dense_offset) as u32,
        }))
    }

    /// Fused evaluation of the universal static map and its public secondary tiling.
    /// This avoids materializing a second full copy of the intermediate images.
    pub fn materialize(&self, frames: &[Vec<Vec<u64>>]) -> Result<Vec<DenseChiplet>> {
        if frames.len() != self.components.len() {
            return Err(invalid("word witness component directory mismatch"));
        }
        for (component, (frames, &count)) in frames.iter().zip(&self.counts).enumerate() {
            let width = self.components[component].matrix.witness_words as usize;
            if frames.len() != count as usize || frames.iter().any(|frame| frame.len() != width) {
                return Err(invalid("word witness local frame/count mismatch"));
            }
        }
        Ok(self
            .shapes
            .iter()
            .map(|shape| {
                let mut ports =
                    vec![vec![0; shape.padded_instances]; usize::from(shape.signature.ports)];
                for run in &shape.runs {
                    let component = &self.components[run.component as usize];
                    let invocation = &component.invocations[run.invocation as usize];
                    for (port, &row) in ports.iter_mut().zip(&invocation.image_rows) {
                        let expression = &component.matrix.rows[row as usize];
                        for (instance, frame) in frames[run.component as usize].iter().enumerate() {
                            port[run.dense_offset + instance] =
                                expression.evaluate_validated(frame);
                        }
                    }
                }
                DenseChiplet {
                    id: shape.signature.id,
                    ports,
                }
            })
            .collect())
    }

    /// Transpose of secondary tiling. Weights on public zero-padding vanish.
    pub fn pullback(&self, weights: &[DenseWeights]) -> Result<ImageWeights> {
        self.validate_weights(weights)?;
        let mut out: ImageWeights = self
            .components
            .iter()
            .zip(&self.counts)
            .map(|(component, &count)| {
                vec![vec![E::ZERO; count as usize]; component.matrix.rows.len()]
            })
            .collect();
        for (shape, weights) in self.shapes.iter().zip(weights) {
            for run in &shape.runs {
                let invocation =
                    &self.components[run.component as usize].invocations[run.invocation as usize];
                for (port, &row) in weights.ports.iter().zip(&invocation.image_rows) {
                    out[run.component as usize][row as usize]
                        .copy_from_slice(&port[run.dense_offset..run.dense_offset + run.instances]);
                }
            }
        }
        Ok(out)
    }

    fn validate_weights(&self, weights: &[DenseWeights]) -> Result<()> {
        if weights.len() != self.shapes.len() {
            return Err(invalid("dense functional chiplet directory mismatch"));
        }
        for (shape, weights) in self.shapes.iter().zip(weights) {
            if weights.id != shape.signature.id
                || weights.ports.len() != usize::from(shape.signature.ports)
                || weights
                    .ports
                    .iter()
                    .any(|port| port.len() != shape.padded_instances)
            {
                return Err(invalid("dense functional shape mismatch"));
            }
        }
        Ok(())
    }

    /// Compose the secondary transpose with all local matrix adjoints. The
    /// image weights are borrowed slices, never another full evaluated table.
    /// Output order is [component][visit][primary word], with affine constants
    /// returned separately. A caller may add its own unused empty PCS carrier.
    pub fn pullback_to_primary(&self, weights: &[DenseWeights]) -> Result<MatrixPullback> {
        self.validate_weights(weights)?;
        let mut images: Vec<Vec<&[E]>> = self
            .components
            .iter()
            .map(|component| vec![&[][..]; component.matrix.rows.len()])
            .collect();
        for (shape, weights) in self.shapes.iter().zip(weights) {
            for run in &shape.runs {
                let component = run.component as usize;
                let invocation = &self.components[component].invocations[run.invocation as usize];
                for (port, &row) in weights.ports.iter().zip(&invocation.image_rows) {
                    images[component][row as usize] =
                        &port[run.dense_offset..run.dense_offset + run.instances];
                }
            }
        }
        let mut offsets = Vec::with_capacity(self.components.len() + 1);
        offsets.push(0usize);
        for (component, &count) in self.components.iter().zip(&self.counts) {
            let local = (component.matrix.witness_words as usize)
                .checked_mul(count as usize)
                .ok_or_else(|| invalid("compact primary adjoint size overflow"))?;
            offsets.push(
                offsets
                    .last()
                    .unwrap()
                    .checked_add(local)
                    .ok_or_else(|| invalid("compact primary adjoint size overflow"))?,
            );
        }
        let mut out = MatrixPullback {
            constant: E::ZERO,
            words: vec![E::ZERO; *offsets.last().unwrap()],
        };
        for (component, (source, &count)) in self.components.iter().zip(&self.counts).enumerate() {
            out.constant += source.matrix.prepare()?.pullback_instances_into(
                &images[component],
                count as usize,
                &mut out.words[offsets[component]..offsets[component + 1]],
            )?;
        }
        Ok(out)
    }
}

fn invalid(detail: &'static str) -> Error {
    Error::new(
        ErrorPath::Description,
        crate::ErrorType::MustNotHappen,
        detail,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        K,
        word_chiplets::matrix::{AffineWord, WordTerm},
    };

    #[test]
    fn secondary_permutation_and_field_map_preserve_the_same_functional() {
        let id = ChipletId(7);
        let idle = ChipletId(13);
        let registry = Registry::new(vec![
            Signature { id: idle, ports: 1 },
            Signature { id, ports: 2 },
        ])
        .unwrap();
        let component = ComponentImages {
            matrix: ComponentMatrix {
                witness_words: 2,
                rows: vec![
                    AffineWord::new(
                        3,
                        [WordTerm {
                            column: 1,
                            coefficient: 1 << 63,
                        }],
                    ),
                    AffineWord::column(0),
                    AffineWord::column(1),
                    AffineWord::new(
                        5,
                        [WordTerm {
                            column: 0,
                            coefficient: 7,
                        }],
                    ),
                ],
            },
            invocations: vec![
                Invocation {
                    chiplet: id,
                    image_rows: vec![2, 0],
                },
                Invocation {
                    chiplet: id,
                    image_rows: vec![1, 3],
                },
            ],
        };
        let components = [component.clone(), component];
        let layout = SecondaryLayout::compile(&registry, &components, &[3, 0]).unwrap();
        let frames = vec![vec![vec![11, 17], vec![19, 23], vec![29, 31]], vec![]];
        let dense = layout.materialize(&frames).unwrap();
        assert_eq!(layout.shapes()[0].live_instances, 6);
        assert_eq!(layout.shapes()[0].padded_instances, 8);
        assert_eq!(layout.shapes()[1].live_instances, 0);
        assert_eq!(dense[1].ports, vec![vec![0]]);
        assert_eq!(
            layout.source(id, 1, 4).unwrap(),
            Some(ImageCell {
                component: 0,
                image_row: 3,
                instance: 1
            })
        );
        assert_eq!(layout.source(id, 1, 6).unwrap(), None);
        let weights: Vec<_> = dense
            .iter()
            .map(|chiplet| DenseWeights {
                id: chiplet.id,
                ports: chiplet
                    .ports
                    .iter()
                    .enumerate()
                    .map(|(port, values)| {
                        values
                            .iter()
                            .enumerate()
                            .map(|(i, _)| {
                                E::new((17 * i + 3 * port + 1) as u64, (i + port + 1) as u64)
                            })
                            .collect()
                    })
                    .collect(),
            })
            .collect();
        let dense_claim = dense
            .iter()
            .zip(&weights)
            .flat_map(|(chiplet, weights)| chiplet.ports.iter().zip(&weights.ports))
            .flat_map(|(values, weights)| values.iter().zip(weights))
            .fold(E::ZERO, |sum, (&value, &weight)| sum + weight * K(value));
        let images = layout.pullback(&weights).unwrap();
        let mut witness_claim = E::ZERO;
        for (component, local_frames) in frames.iter().enumerate() {
            for (instance, frame) in local_frames.iter().enumerate() {
                let row_weights: Vec<_> =
                    images[component].iter().map(|row| row[instance]).collect();
                witness_claim += components[component]
                    .matrix
                    .pullback(&row_weights)
                    .unwrap()
                    .evaluate(frame)
                    .unwrap();
            }
        }
        assert_eq!(dense_claim, witness_claim);
        let compact_witness: Vec<_> = frames.iter().flatten().flatten().copied().collect();
        let fused = layout.pullback_to_primary(&weights).unwrap();
        assert_eq!(fused.evaluate(&compact_witness).unwrap(), dense_claim);
        // Ignoring a port or treating a padded cell as live changes the claim.
        let mut changed = dense.clone();
        changed[0].ports[1][6] = 1;
        let changed_claim = changed
            .iter()
            .zip(&weights)
            .flat_map(|(chiplet, weights)| chiplet.ports.iter().zip(&weights.ports))
            .flat_map(|(values, weights)| values.iter().zip(weights))
            .fold(E::ZERO, |sum, (&value, &weight)| sum + weight * K(value));
        assert_ne!(changed_claim, witness_claim);
    }

    #[test]
    fn malformed_public_routing_is_rejected_even_for_unvisited_components() {
        let id = ChipletId(1);
        let registry = Registry::new(vec![Signature { id, ports: 1 }]).unwrap();
        let matrix = ComponentMatrix {
            witness_words: 1,
            rows: vec![AffineWord::column(0)],
        };
        for invocations in [
            vec![],
            vec![Invocation {
                chiplet: id,
                image_rows: vec![1],
            }],
            vec![
                Invocation {
                    chiplet: id,
                    image_rows: vec![0],
                },
                Invocation {
                    chiplet: id,
                    image_rows: vec![0],
                },
            ],
            vec![Invocation {
                chiplet: ChipletId(2),
                image_rows: vec![0],
            }],
        ] {
            let components = [ComponentImages {
                matrix: matrix.clone(),
                invocations,
            }];
            assert!(SecondaryLayout::compile(&registry, &components, &[0]).is_err());
        }
    }
}
