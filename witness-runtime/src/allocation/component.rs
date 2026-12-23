//! Owned component blocks. Tuple boundaries are WGC metadata, never parsed.
use super::*;
use std::ops::Range;

pub struct Buffers {
    core: super::Buffers,
    permutation: [Box<[Buffer]>; 2],
    output: [Box<[MaybeUninit<ComponentLayout>]>; 2],
}

#[derive(Debug, PartialEq, Eq)]
pub struct ComponentLayout {
    pub words: Box<[u64]>,
    pub instances: usize,
    pub stride: usize,
    pub tuples: &'static [Range<usize>],
}
impl ComponentLayout {
    pub fn instance(&self, instance: usize) -> &[u64] {
        assert!(instance < self.instances);
        &self.words[instance * self.stride..(instance + 1) * self.stride]
    }
    pub fn tuple(&self, instance: usize, slot: usize) -> &[u64] {
        &self.instance(instance)[self.tuples[slot].clone()]
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct PermutationSide {
    pub components: Box<[ComponentLayout]>,
}
impl std::ops::Index<usize> for PermutationSide {
    type Output = ComponentLayout;
    fn index(&self, id: usize) -> &ComponentLayout {
        &self.components[id]
    }
}

impl<const C: usize> AllocationPlan<C> {
    pub fn allocate_components(&self) -> Buffers {
        let mut core = self.total;
        core.permutation = [0; 2];
        Buffers {
            core: super::Buffers::new(core, None),
            output: array::from_fn(|_| Box::new_uninit_slice(C)),
            permutation: array::from_fn(|side| {
                self.components
                    .iter()
                    .map(|c| Box::<[u64]>::new_uninit_slice(c.count * c.stride.permutation[side]))
                    .collect()
            }),
        }
    }
    pub fn component_batches<'a>(
        &'a self,
        buffers: &'a mut Buffers,
    ) -> impl Iterator<Item = Batch<'a>> {
        let mut core = buffers.core.borrow();
        let [left, right] = &mut buffers.permutation;
        let mut indices = self.order.as_ref();
        self.components
            .iter()
            .enumerate()
            .zip(left.iter_mut().zip(right.iter_mut()))
            .filter_map(move |((component, c), (left, right))| {
                if c.count == 0 {
                    return None;
                }
                let (batch, rest) = indices.split_at(c.count);
                indices = rest;
                let mut size = Layout::ZERO.advance(c.stride, c.count);
                size.permutation = [0; 2];
                let mut destinations = core.take(size);
                destinations.permutation = [left.as_mut(), right.as_mut()];
                Some(Batch {
                    component,
                    indices: batch,
                    destinations,
                    stride: c.stride,
                })
            })
    }
}

/// # Safety
/// Every word in these buffers must have been initialized by the validated WG2 schedule.
pub unsafe fn finish<const C: usize>(
    components: &[ComponentRange; C],
    buffers: Buffers,
    tuples: &'static [[&'static [Range<usize>]; 2]; C],
) -> Images<Box<[u64]>, PermutationSide> {
    let Buffers {
        core,
        permutation,
        output,
    } = buffers;
    // SAFETY: the caller's coverage guarantee includes all core buffers.
    let core = core.map(|buffer| unsafe { buffer.assume_init() });
    let mut sides =
        permutation
            .into_iter()
            .zip(output)
            .enumerate()
            .map(|(side, (buffers, mut output))| {
                for (id, (buffer, dst)) in buffers
                    .into_vec()
                    .into_iter()
                    .zip(output.iter_mut())
                    .enumerate()
                {
                    dst.write(ComponentLayout {
                        // SAFETY: same coverage guarantee, for this component's side.
                        words: unsafe { buffer.assume_init() },
                        instances: components[id].count,
                        stride: components[id].stride.permutation[side],
                        tuples: tuples[id][side],
                    });
                }
                // SAFETY: one initialized entry per component, including unused ones.
                PermutationSide {
                    components: unsafe { output.assume_init() },
                }
            });
    Images {
        witness: core.witness,
        boolean: core.boolean,
        field: core.field,
        permutation: [sides.next().unwrap(), sides.next().unwrap()],
    }
}
