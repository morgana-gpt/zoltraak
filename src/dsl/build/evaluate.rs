//! Reference evaluation uses extracted coefficient runs, never native helpers.
use super::*;

#[derive(Default)]
pub(super) struct Evaluation {
    applications: HashMap<usize, Vec<u128>>,
}

impl Evaluation {
    pub(super) fn read(&mut self, c: &BuiltComponent, x: AffineUN, w: &[u64]) -> Vec<u64> {
        let expr = c.expression(x);
        let mut result = expr.constant.clone();
        result.resize(width(x.n).div_ceil(64), 0);
        for t in &expr.terms {
            let words = match t.source {
                Source::Witness(loc) => c.witness.read(w, loc),
                Source::Application(id, lane) => {
                    if !self.applications.contains_key(&id) {
                        let app = &c.ir.applications[id];
                        let args: Vec<_> = app
                            .arguments
                            .iter()
                            .map(|&arg| {
                                let v = self.read(c, arg, w);
                                v[0] as u128 | ((v.get(1).copied().unwrap_or(0) as u128) << 64)
                            })
                            .collect();
                        let values = c.ir.defs[app.definition].evaluate(&args);
                        self.applications.insert(id, values);
                    }
                    let v = self.applications[&id][lane];
                    vec![v as u64, (v >> 64) as u64]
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

    pub fn evaluate_outputs(&self, w: &[u64]) -> Vec<Vec<u64>> {
        assert_eq!(w.len(), self.witness.stride_words);
        let mut cache = Evaluation::default();
        self.ir
            .outputs
            .iter()
            .map(|&x| cache.read(self, x, w))
            .collect()
    }
}
