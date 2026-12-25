//! Reference evaluation uses extracted coefficient runs, never native helpers.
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
