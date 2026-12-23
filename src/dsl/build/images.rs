//! Runtime WG2 image writer for a program whose advice is produced by the
//! recursive verifier. Compile each affine slice once, before any instances
//! are known. In particular, a field scale remains one field operation.
use super::{
    AffineDefinition, AffineUN, BuiltComponent, BuiltProgram, Image, Source, layout, wiring,
};
use crate::{E, verifier::Wg2};
use zoltraak_witness_runtime::allocation::{ComponentRange, Images, Layout};

enum Op {
    Xor { src: usize, dst: usize, mask: u64 },
    Scale { word: usize, by: E },
}

// Scratch starts with the physical witness, then two words per scale,
// then the ABC, Boolean and permutation images in WG2 order.
struct Writer {
    widths: [usize; 9],
    initial: Vec<u64>,
    ops: Vec<Op>,
    tuples: [Vec<usize>; 2],
}

impl Writer {
    fn new(c: &BuiltComponent) -> Self {
        let w = c.frame_words();
        let a = c.boolean.layout.stride_words;
        let b = c.field.layout.stride_words;
        let [l, r] = c.permutation.each_ref().map(|s| s.layout.stride_words);
        let widths = [w, a, a, a, b, b, b, l, r];
        let start = w + 2 * c.applications().len();
        let n = start + widths[1..].iter().sum::<usize>();
        let tuples = c.permutation.each_ref().map(|side| {
            side.tuples
                .iter()
                .map(|t| t.iter().map(|v| v.location.bits).sum())
                .collect()
        });
        let mut plan = Self {
            widths,
            initial: vec![0; n],
            ops: vec![],
            tuples,
        };
        for (i, app) in c.applications().iter().enumerate() {
            let AffineDefinition::FieldScale(by) = *c.definitions()[app.definition] else {
                unreachable!("the recursive program only applies constant field scales")
            };
            let word = w + 2 * i;
            plan.assign(c, app.arguments[0], 0, word * 64, 128);
            plan.ops.push(Op::Scale { word, by });
        }
        for t in c.targets() {
            let k = match t.location.image {
                Image::Boolean(i) => 1 + i,
                Image::Field(i) => 4 + i,
                Image::Left => 7,
                Image::Right => 8,
            };
            let base = start + widths[1..k].iter().sum::<usize>();
            for p in c.image_layout(t.location.image).parts(t.location) {
                plan.assign(c, t.expression, p.logical, 64 * base + p.offset, p.bits);
            }
        }
        plan
    }

    fn assign(&mut self, c: &BuiltComponent, x: AffineUN, offset: usize, dst: usize, n: usize) {
        let e = c.expression(x);
        wiring::chunks(offset, dst, n, |s, d, mask| {
            self.initial[d / 64] ^=
                ((e.constant.get(s / 64).copied().unwrap_or_default() >> (s % 64)) & mask)
                    << (d % 64);
        });
        let mut copy = |src, dst, bits| {
            wiring::chunks(src, dst, bits, |src, dst, mask| {
                self.ops.push(Op::Xor { src, dst, mask })
            })
        };
        for term in &e.terms {
            let first = offset.max(term.dst_offset);
            let end = (offset + n).min(term.dst_offset + term.length);
            if first >= end {
                continue;
            }
            let src = term.src_offset + first - term.dst_offset;
            let out = dst + first - offset;
            match term.source {
                Source::Witness(x) => {
                    for part in layout::slice(c.witness.parts(x.location), src, end - first) {
                        copy(part.offset, out + part.logical, part.bits);
                    }
                }
                Source::Application(i, 0) => {
                    copy((c.frame_words() + 2 * i) * 64 + src, out, end - first)
                }
                _ => unreachable!(),
            }
        }
    }

    fn write(&self, rows: &[Vec<u64>], out: &mut [&mut [u64]; 9]) {
        let mut tmp = vec![0; self.initial.len()];
        for (i, frame) in rows.iter().enumerate() {
            let w = self.widths[0];
            tmp[..w].copy_from_slice(frame);
            tmp[w..].copy_from_slice(&self.initial[w..]);
            for op in &self.ops {
                match *op {
                    Op::Xor { src, dst, mask } => {
                        tmp[dst / 64] ^= ((tmp[src / 64] >> (src % 64)) & mask) << (dst % 64)
                    }
                    Op::Scale { word, by } => {
                        use primitives::field::F128;
                        let v = F128::new(tmp[word], tmp[word + 1]) * F128::new(by.c0, by.c1);
                        tmp[word] = v.c0;
                        tmp[word + 1] = v.c1;
                    }
                }
            }
            out[0][i * w..(i + 1) * w].copy_from_slice(frame);
            let mut pos = tmp.len();
            for k in (1..9).rev() {
                let width = self.widths[k];
                pos -= width;
                out[k][i * width..(i + 1) * width].copy_from_slice(&tmp[pos..pos + width]);
            }
        }
    }
}

pub(crate) struct FrameImages(Vec<Writer>);
impl FrameImages {
    pub(crate) fn new(b: &BuiltProgram) -> Self {
        Self(b.components.iter().map(Writer::new).collect())
    }
    pub(crate) fn generate(&self, frames: &[Vec<Vec<u64>>]) -> Generated {
        assert_eq!(self.0.len(), frames.len());
        let layout = |a: [usize; 9]| Layout {
            witness: a[0],
            boolean: a[1],
            field: a[4],
            permutation: [a[7], a[8]],
        };
        let mut total = [0usize; 9];
        let components = self
            .0
            .iter()
            .zip(frames)
            .map(|(plan, rows)| {
                let info = ComponentRange {
                    base: layout(total),
                    stride: layout(plan.widths),
                    count: rows.len(),
                };
                for (n, step) in total.iter_mut().zip(plan.widths) {
                    *n += step * rows.len();
                }
                info
            })
            .collect();
        let mut buffers = total.map(|n| vec![0u64; n].into_boxed_slice());
        let mut tails = buffers.each_mut().map(|b| b.as_mut());
        let mut jobs = Vec::new();
        for (plan, component) in self.0.iter().zip(frames) {
            let batch = (32768 / plan.initial.len().max(1)).max(1);
            for rows in component.chunks(batch) {
                let out = std::array::from_fn(|k| {
                    let (out, tail) =
                        std::mem::take(&mut tails[k]).split_at_mut(rows.len() * plan.widths[k]);
                    tails[k] = tail;
                    out
                });
                jobs.push((plan, rows, out));
            }
        }
        parallel::chunks_mut(&mut jobs, 1, |_, job| {
            let (plan, rows, out) = &mut job[0];
            plan.write(rows, out);
        });
        let [witness, a, b, c, x, y, z, l, r] = buffers;
        let images = Images {
            witness,
            boolean: [a, b, c],
            field: [x, y, z],
            permutation: [l, r],
        };
        Generated { images, components }
    }
    pub(crate) fn tuples(&self) -> Vec<[&[usize]; 2]> {
        self.0
            .iter()
            .map(|w| w.tuples.each_ref().map(Vec::as_slice))
            .collect()
    }
}
pub(crate) struct Generated {
    images: Images<Box<[u64]>>,
    components: Vec<ComponentRange>,
}
impl Generated {
    pub(crate) fn view<'a>(&'a self, tuple_bits: &'a [[&'a [usize]; 2]]) -> Wg2<'a> {
        Wg2 {
            images: &self.images,
            components: &self.components,
            tuple_bits,
        }
    }
}
