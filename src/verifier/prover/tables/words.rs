//! Direct evaluation for sparse Boolean components without generated WG2
//! images. A source bit can contribute to several lanes in the result word.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Formula {
    constant: u64,
    masks: Vec<(usize, u32, u64)>,
}

impl Formula {
    fn compile(entries: impl Iterator<Item = (Option<u32>, u64)>) -> Self {
        let mut shifts = BTreeMap::<(usize, u32), u64>::new();
        let mut constant = 0;
        for (column, mut lanes) in entries {
            let Some(column) = column else {
                constant ^= lanes;
                continue;
            };
            // A rotation plus output mask covers every source lane with this
            // displacement. XOR cancels repeated coefficients.
            while lanes != 0 {
                let lane = lanes.trailing_zeros();
                let shift = lane.wrapping_sub(column) % 64;
                *shifts.entry((column as usize / 64, shift)).or_default() ^= 1 << lane;
                lanes &= lanes - 1;
            }
        }
        Self {
            constant,
            masks: shifts
                .into_iter()
                .filter(|(_, mask)| *mask != 0)
                .map(|((word, shift), mask)| (word, shift, mask))
                .collect(),
        }
    }

    fn apply(&self, columns: &[Vec<u64>], first: usize, out: &mut [u64]) {
        out.fill(self.constant);
        for &(word, shift, mask) in &self.masks {
            if let Some(column) = columns.get(word) {
                for (v, &src) in out.iter_mut().zip(&column[first..]) {
                    *v ^= src.rotate_left(shift) & mask;
                }
            }
        }
    }
}

pub(super) struct Plans {
    gates: [Vec<Formula>; 3],
    tuples: [Vec<Formula>; 2],
}

pub(super) fn compile(program: &Program) -> Vec<Option<Plans>> {
    let mut groups: Vec<_> = program
        .components
        .iter()
        .map(|c| {
            let plain = program.profile.boolean == BooleanBackend::Rs64Component
                && !c.keccak
                && c.view == View::Bit
                && c.boolean_words.is_none();
            plain.then(|| BTreeMap::<(usize, usize), Vec<_>>::new())
        })
        .collect();
    for e in &program.tensor {
        let group = &mut groups[e.component as usize];
        if e.coefficient[1] != 0 {
            *group = None;
            continue;
        }
        let Some(group) = group else { continue };
        let ch = e.channel as usize;
        let (row, mask) = if ch < 6 {
            (e.row as usize / 64, e.coefficient[0] << (e.row % 64))
        } else {
            (e.row as usize, e.coefficient[0])
        };
        group.entry((ch, row)).or_default().push((e.column, mask));
    }
    groups
        .into_iter()
        .map(|g| {
            g.map(|g| {
                let rows = |ch| {
                    let mut rows = Vec::new();
                    for (&(_, row), terms) in g.range((ch, 0)..=(ch, usize::MAX)) {
                        rows.resize_with(row, Formula::default);
                        rows.push(Formula::compile(terms.iter().copied()));
                    }
                    rows
                };
                Plans {
                    gates: std::array::from_fn(|j| rows(j + 3)),
                    tuples: std::array::from_fn(|j| rows(j + 6)),
                }
            })
        })
        .collect()
}

pub(in crate::verifier::prover) struct Words<'a> {
    plans: &'a Plans,
    pub(super) columns: Vec<Vec<u64>>,
    n: usize,
}

impl<'a> Words<'a> {
    pub(super) fn new(
        plans: &'a Plans,
        tiles: &[&Tile],
        width: usize,
        n: usize,
        source: &[u64],
    ) -> Self {
        let columns = parallel::map_collect(width / 64, |word| {
            let mut values = vec![0; n];
            for t in tiles {
                let start = t.local.offset as usize / 64;
                if word < start || word - start >= 1 << (t.local.free_bits - 6) {
                    continue;
                }
                let b = t.instance_bits as usize;
                let y = offset(n as u64, b) as usize;
                let src = t.source_offset as usize / 64 + ((word - start) << b);
                let live = source.get(src..).unwrap_or_default();
                for (d, &v) in values[y..y + (1 << b)].iter_mut().zip(live) {
                    *d ^= v;
                }
            }
            values
        });
        Self { plans, columns, n }
    }

    pub fn groups(&self) -> usize {
        self.plans.gates.iter().map(Vec::len).max().unwrap()
    }

    pub fn boolean(&self, row: usize, channel: usize) -> Vec<u64> {
        let mut out = vec![0; self.n];
        if let Some(f) = self.plans.gates[channel].get(row) {
            f.apply(&self.columns, 0, &mut out);
        }
        out
    }

    pub fn fingerprints(
        &self,
        side: usize,
        row: usize,
        gamma: &[F128],
        beta: F128,
        first: usize,
        dst: &mut [F128],
    ) {
        let rows = self.plans.tuples[side].get(row..).unwrap_or_default();
        let mut scratch = vec![0; dst.len()];
        dst.fill(beta);
        for (f, &weight) in rows.iter().zip(gamma) {
            if f.masks.is_empty() && f.constant == 0 {
                continue;
            }
            f.apply(&self.columns, first, &mut scratch);
            for (d, &v) in dst.iter_mut().zip(&scratch) {
                *d += weight.mul_base(F64(v));
            }
        }
    }
}
