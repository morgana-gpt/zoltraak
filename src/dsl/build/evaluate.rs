//! Reference evaluation of ordinary DSL rows uses extracted coefficient runs.
use super::*;

#[derive(Default)]
pub(super) struct Evaluation {
    applications: HashMap<usize, Vec<Vec<u64>>>,
}

impl Evaluation {
    pub(super) fn read(&mut self, c: &BuiltComponent, x: AffineUN, w: &[u64]) -> Vec<u64> {
        let expr = c.expression(x);
        let mut result = expr.constant.clone();
        result.resize(x.bits.div_ceil(64), 0);
        for t in &expr.terms {
            let words = match t.source {
                Source::Witness(x) => c.witness.read(w, x.location),
                Source::Application(id, lane) => {
                    if !self.applications.contains_key(&id) {
                        let app = &c.ir.applications[id];
                        let args: Vec<_> = app
                            .arguments
                            .iter()
                            .map(|&arg| self.read(c, arg, w))
                            .collect();
                        let values = c.ir.defs[app.definition].evaluate(&args);
                        self.applications.insert(id, values);
                    }
                    self.applications[&id][lane].clone()
                }
            };
            wiring::chunks(t.src_offset, t.dst_offset, t.length, |src, dst, mask| {
                result[dst / 64] ^= ((words[src / 64] >> (src % 64)) & mask) << (dst % 64);
            });
        }
        result
    }
}
impl BuiltComponent {
    pub fn evaluate(&self, x: AffineUN, w: &[u64]) -> Vec<u64> {
        assert_eq!(w.len(), self.witness.stride_words);
        Evaluation::default().read(self, x, w)
    }

    /// Private outputs cannot be recovered from W and return None.
    pub fn evaluate_outputs(&self, w: &[u64]) -> Vec<Option<Vec<u64>>> {
        assert_eq!(w.len(), self.witness.stride_words);
        let mut cache = Evaluation::default();
        self.ir
            .outputs
            .iter()
            .map(|&x| self.ir.exprs[x.id].as_ref().map(|_| cache.read(self, x, w)))
            .chain(self.ir.forwarded_bits().iter().map(|_| None))
            .collect()
    }
}

impl BuiltProgram {
    /// Diagnostic for trusted WG2 fixtures. Check local constraints and balance
    /// the two permutation images together with the supplied public tuples.
    /// This assumes the writer computed its images from the supplied frames.
    pub fn check_witness<const C: usize>(
        &self,
        witness: &zoltraak_witness_runtime::allocation::Witness<C>,
        mut sides: [Vec<Vec<u64>>; 2],
    ) -> bool {
        if self.components.len() != C {
            return false;
        }
        for (id, c) in self.components.iter().enumerate() {
            let range = &witness.components[id];
            if range.stride.witness != c.frame_words() {
                return false;
            }
            for i in 0..range.count {
                let frame = witness.frame(id, i);
                if !c.satisfies(frame) {
                    return false;
                }
                if let Some(port) = c.custom() {
                    let (input, output) = port.split_frame(frame).unwrap();
                    sides[1].push([&[0, id as u64][..], input, output].concat());
                    continue;
                }
                for (side, tuples) in sides.iter_mut().enumerate() {
                    let data = witness.permutation_instance(id, i, side);
                    let image = [Image::Left, Image::Right][side];
                    for (start, bits) in c.tuple_ranges(image) {
                        tuples.push(read_tuple(data, start, bits));
                    }
                }
            }
        }
        // Tuples are zero-extended to the common width. Preserve multiplicity,
        // including that of tuples whose every word is zero.
        for side in &mut sides {
            for tuple in &mut *side {
                while tuple.last() == Some(&0) {
                    tuple.pop();
                }
            }
            side.sort_unstable();
        }
        sides[0] == sides[1]
    }
}

fn read_tuple(image: &[u64], start: usize, bits: usize) -> Vec<u64> {
    let mut words = vec![0; bits.div_ceil(64)];
    wiring::chunks(start, 0, bits, |src, dst, mask| {
        words[dst / 64] |= ((image[src / 64] >> (src % 64)) & mask) << (dst % 64);
    });
    words
}

#[test]
fn unaligned_tuple_stops_at_the_next_slot() {
    assert_eq!(read_tuple(&[u64::MAX, u64::MAX], 61, 7), [0x7f]);
    assert_eq!(read_tuple(&[1 << 63, 5], 63, 65), [11, 0]);
}
