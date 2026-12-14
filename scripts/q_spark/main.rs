//! Run as an example on the pinned vspark branch. See docs/q_spark.txt.
mod extract;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
struct Edge {
    x: u32,
    y: u32,
    id: u32,
}
use std::collections::HashMap;
type Roots = [Vec<Edge>; 4];
const NODE: u32 = 1 << 31;
type Size = (u32, u32);
const FULL: Size = (20, 21);

struct Block {
    size: Size,
    body: Vec<Edge>,
}
#[derive(Default)]
struct Graph {
    blocks: Vec<Block>,
    roots: Roots,
}
impl Edge {
    fn child(self) -> Option<usize> {
        self.id.checked_sub(NODE).map(|i| i as usize)
    }
    fn shift(self, x: u32, y: u32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..self
        }
    }
}

impl Graph {
    fn build(raw: &Roots, levels: &[Size], literal: bool) -> Self {
        let mut g = Graph {
            roots: raw.clone(),
            ..Graph::default()
        };
        let mut prev = (0, 0);
        for &(a, b) in levels {
            assert!(a >= prev.0 && b >= prev.1 && (a, b) != prev && a <= 20 && b <= 21);
            prev = (a, b);
            let mut dict = HashMap::<&[Edge], u32>::new();
            let mut scratch = Vec::new();
            // Work across all four selectors with one dictionary.
            let mut ranges = Vec::new();
            for (o, v) in g.roots.iter_mut().enumerate() {
                let key = |e: &Edge| (e.x >> a, e.y >> b);
                v.sort_unstable_by_key(|e| (key(e), *e));
                for group in v.chunk_by(|l, r| key(l) == key(r)) {
                    let (x, y) = key(&group[0]);
                    let (x, y) = (x << a, y << b);
                    let start = scratch.len();
                    scratch.extend(group.iter().map(|e| Edge {
                        x: e.x - x,
                        y: e.y - y,
                        id: e.id,
                    }));
                    ranges.push((o, x, y, start..scratch.len()));
                }
                v.clear();
            }
            for (o, x, y, r) in ranges {
                let body = &scratch[r];
                if body.len() == 1 && !literal {
                    g.roots[o].push(body[0].shift(x, y));
                    continue;
                }
                let id = *dict.entry(body).or_insert_with(|| {
                    let id = NODE + g.blocks.len() as u32;
                    g.blocks.push(Block {
                        size: (a, b),
                        body: body.to_vec(),
                    });
                    id
                });
                g.roots[o].push(Edge { x, y, id });
            }
        }
        g
    }

    // Inline children whose definition plus calls do not save instructions.
    fn prune(&mut self) {
        let mut refs = vec![0usize; self.blocks.len()];
        for e in self.roots.iter().flatten() {
            if let Some(i) = e.child() {
                refs[i] += 1
            }
        }
        for i in (0..self.blocks.len()).rev() {
            let n = self.blocks[i].body.len();
            let r = refs[i];
            assert!(r > 0);
            let keep = n * r > n + r;
            for e in &self.blocks[i].body {
                if let Some(j) = e.child() {
                    refs[j] += if keep { 1 } else { r };
                }
            }
            if !keep {
                refs[i] = 0;
            }
        }
        let mut map = vec![0u32; refs.len()];
        let mut kept = Vec::new();
        fn emit(e: Edge, old: &[Block], map: &[u32], out: &mut Vec<Edge>) {
            match e.child() {
                None => out.push(e),
                Some(i) if map[i] != 0 => out.push(Edge { id: map[i], ..e }),
                Some(i) => {
                    for c in &old[i].body {
                        emit(c.shift(e.x, e.y), old, map, out)
                    }
                }
            }
        }
        for (i, b) in self.blocks.iter().enumerate() {
            if refs[i] == 0 {
                continue;
            }
            let mut body = Vec::new();
            for &e in &b.body {
                emit(e, &self.blocks, &map, &mut body);
            }
            map[i] = NODE + kept.len() as u32;
            kept.push(Block { size: b.size, body });
        }
        for v in &mut self.roots {
            let mut out = Vec::new();
            for &e in v.iter() {
                emit(e, &self.blocks, &map, &mut out);
            }
            *v = out;
        }
        self.blocks = kept;
    }
    fn count(&self) -> usize {
        self.roots.iter().map(Vec::len).sum::<usize>()
            + self.blocks.iter().map(|b| b.body.len()).sum::<usize>()
    }
    fn verify(&self, raw: &Roots) {
        fn expand(
            g: &Graph,
            v: &[Edge],
            limit: usize,
            size: Size,
            x: u32,
            y: u32,
            out: &mut Vec<Edge>,
        ) {
            for &e in v {
                let child = e.child();
                let (a, b) = child.map_or((0, 0), |i| {
                    assert!(i < limit);
                    g.blocks[i].size
                });
                assert!(a <= size.0 && b <= size.1);
                assert!(e.x < 1 << size.0 && e.y < 1 << size.1);
                assert_eq!((e.x % (1 << a), e.y % (1 << b)), (0, 0));
                if let Some(i) = child {
                    expand(g, &g.blocks[i].body, i, (a, b), x + e.x, y + e.y, out);
                } else {
                    out.push(e.shift(x, y));
                }
            }
        }
        for (v, want) in self.roots.iter().zip(raw) {
            let mut out = Vec::with_capacity(want.len());
            expand(self, v, self.blocks.len(), FULL, 0, 0, &mut out);
            out.sort_unstable();
            assert!(out == *want, "mismatch after expansion");
        }
    }
    fn report(&self, label: &str, raw: &Roots) {
        self.verify(raw);
        let mut scalar = 0;
        let mut depth = Vec::new();
        for b in self.blocks.iter().map(|b| &b.body).chain(&self.roots) {
            scalar += b.iter().filter(|e| e.id < NODE).count();
            let d = 1 + b
                .iter()
                .filter_map(|e| e.child().map(|i| depth[i]))
                .max()
                .unwrap_or(0usize);
            depth.push(d);
        }
        let total = self.count();
        println!(
            "{label}: patches={total} scalar={scalar} calls={} templates={} depth={} roots={:?}",
            total - scalar,
            self.blocks.len(),
            depth.iter().max().unwrap(),
            self.roots.each_ref().map(Vec::len)
        );
    }
}
// A two-level control. Search rectangular tiles as well as the published square.
fn sweep(raw: &Roots) {
    let sizes: Vec<_> = (2..=11)
        .flat_map(|x| (2..=11).map(move |y| (x, y)))
        .collect();
    let mut results = Vec::new();
    for chunk in sizes.chunks(6) {
        std::thread::scope(|s| {
            let tasks: Vec<_> = chunk
                .iter()
                .map(|&size| {
                    s.spawn(move || {
                        let mut g = Graph::build(raw, &[size], true);
                        let original = g.count();
                        g.prune();
                        (size, original, g.count())
                    })
                })
                .collect();
            for t in tasks {
                results.push(t.join().unwrap())
            }
        });
    }
    for inline in [false, true] {
        let &(size, literal, pruned) = results
            .iter()
            .min_by_key(|&&(_, a, b)| if inline { b } else { a })
            .unwrap();
        let mut g = Graph::build(raw, &[size], true);
        if inline {
            g.prune()
        }
        assert_eq!(g.count(), if inline { pruned } else { literal });
        g.report(&format!("best two levels {size:?} inline={inline}"), raw);
    }
}
impl Graph {
    // Factor identical aligned subrectangles across the remaining patches.
    // Already shared children that cross a boundary stay in the parent.
    fn refine(&mut self, size: Size, mode: Mode) {
        let (a, b) = size;
        let sizes: Vec<_> = self
            .blocks
            .iter()
            .map(|v| v.size)
            .chain([FULL; 4])
            .collect();
        let mut ranges = Vec::new();
        let mut scratch = Vec::new();
        let mut parents: Vec<_> = self
            .blocks
            .iter_mut()
            .map(|v| &mut v.body)
            .chain(&mut self.roots)
            .collect();
        let key = |e: &Edge| {
            let group = match mode {
                Mode::Any => 0,
                Mode::Id => e.id,
                Mode::Shape => e.child().map_or(0, |j| 32 * sizes[j].0 + sizes[j].1),
            };
            (e.x >> a, e.y >> b, group)
        };
        let mut edges = Vec::new();
        for (i, v) in parents.iter_mut().enumerate() {
            let (u, w) = sizes[i];
            if a > u || b > w || size == (u, w) || v.len() < 2 {
                continue;
            }
            edges.clear();
            v.retain(|&e| {
                let (x, y) = e.child().map_or((0, 0), |j| sizes[j]);
                if x <= a && y <= b && (x, y) != size {
                    edges.push(e);
                    false
                } else {
                    true
                }
            });
            edges.sort_unstable_by_key(|e| (key(e), *e));
            for group in edges.chunk_by(|l, r| key(l) == key(r)) {
                if group.len() == 1 {
                    v.push(group[0]);
                    continue;
                }
                let (x, y, _) = key(&group[0]);
                let (x, y) = (x << a, y << b);
                let start = scratch.len();
                scratch.extend(group.iter().map(|e| Edge {
                    x: e.x - x,
                    y: e.y - y,
                    id: e.id,
                }));
                ranges.push((i, x, y, start..scratch.len()));
            }
        }
        let mut dict = HashMap::<&[Edge], (usize, Option<u32>)>::new();
        for (_, _, _, r) in &ranges {
            dict.entry(&scratch[r.clone()]).or_default().0 += 1;
        }
        let mut new = Vec::new();
        for (i, x, y, r) in ranges {
            let body = &scratch[r];
            let (n, id) = dict.get_mut(body).unwrap();
            if *n * body.len() > *n + body.len() {
                let id = *id.get_or_insert_with(|| {
                    let id = NODE + (sizes.len() - 4 + new.len()) as u32;
                    new.push(Block {
                        size,
                        body: body.to_vec(),
                    });
                    id
                });
                parents[i].push(Edge { x, y, id });
            } else {
                parents[i].extend(body.iter().map(|e| e.shift(x, y)))
            }
        }
        self.blocks.extend(new);
    }

    fn finish(&mut self) {
        // Child extents never exceed their parent and at least one axis shrinks.
        // Inlining can expose equal definitions created on separate passes.
        // Canonicalize the child order and intern them until counts stabilize.
        loop {
            let before = self.blocks.len();
            let mut ids = vec![0; before];
            let mut blocks: Vec<_> = std::mem::take(&mut self.blocks)
                .into_iter()
                .enumerate()
                .collect();
            blocks.sort_by_key(|(_, b)| b.size.0 + b.size.1);
            let mut dict = HashMap::new();
            let remap = |e: &mut Edge, ids: &[u32]| {
                if let Some(i) = e.child() {
                    assert!(ids[i] >= NODE);
                    e.id = ids[i];
                }
            };
            for (i, mut b) in blocks {
                for e in &mut b.body {
                    remap(e, &ids);
                }
                b.body.sort_unstable();
                ids[i] = *dict.entry((b.size, b.body.clone())).or_insert_with(|| {
                    let id = NODE + self.blocks.len() as u32;
                    self.blocks.push(b);
                    id
                });
            }
            for e in self.roots.iter_mut().flatten() {
                remap(e, &ids);
            }
            self.prune();
            if before == self.blocks.len() {
                break;
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
enum Mode {
    Any,
    Id,
    Shape,
}
fn refine(g: &mut Graph, mode: Mode) {
    for p in 1u32..=30 {
        for x in p.saturating_sub(18)..=p.min(18) {
            g.refine((x, p - x), mode);
        }
    }
    g.finish();
}
use rcs::{
    E,
    recursive_tensor::{Description, NodeId, Patch},
};
use std::path::Path;

fn materialize(g: &Graph, coeffs: &[(u64, u64)]) -> (Description, Vec<NodeId>) {
    let mut d = Description::new(2);
    let one = d.scalar(E::ONE);
    let mut ids = Vec::new();
    for (size, body) in g
        .blocks
        .iter()
        .map(|b| (b.size, &b.body))
        .chain(g.roots.iter().map(|v| (FULL, v)))
    {
        let mut patches = Vec::with_capacity(body.len());
        for &e in body {
            let (id, scale) = match e.child() {
                None => {
                    let (lo, hi) = coeffs[e.id as usize];
                    (one, E::new(lo, hi))
                }
                Some(i) => (ids[i], E::ONE),
            };
            let bits = d.axis_bits(id).unwrap();
            patches.push(Patch::scaled(
                id,
                vec![(e.x as usize) >> bits[0], (e.y as usize) >> bits[1]],
                scale,
            ));
        }
        ids.push(
            d.tensor(vec![size.0 as usize, size.1 as usize], patches)
                .unwrap(),
        );
    }
    d.validate().unwrap();
    assert_eq!(g.count(), d.patch_count());
    let roots = ids.split_off(g.blocks.len());
    (d, roots)
}

fn check(g: &Graph, raw: &Roots, coeffs: &[(u64, u64)], double: bool, path: &Path) -> Vec<E> {
    let (mut d, roots) = materialize(g, coeffs);
    let n = d.patch_count();
    // Serialize and reload the actual branch format, including named root order.
    let json = serde_json::to_vec(&(&d, &roots)).unwrap();
    std::fs::write(path, &json).unwrap();
    let (loaded, ids): (Description, Vec<NodeId>) = serde_json::from_slice(&json).unwrap();
    assert_eq!(loaded.patch_count(), n);
    for (r, v) in ids.iter().zip(raw) {
        let expanded = loaded.sparse_entries(*r).unwrap();
        assert_eq!(expanded.len(), v.len());
        for ((xy, c), e) in expanded.into_iter().zip(v) {
            assert_eq!(xy, [e.x as usize, e.y as usize]);
            assert_eq!((c.c0, c.c1), coeffs[e.id as usize]);
        }
    }
    let x: Vec<_> = (1..=21).map(|i| E::new(71 * i, 11 * i)).collect();
    let y: Vec<_> = (1..=22).map(|i| E::new(19 * i, 53 * i)).collect();
    let values = loaded.evaluate_roots(&ids, &[&x[..20], &y[..21]]).unwrap();
    println!(
        "vspark verified {} patches={n} nodes={}",
        path.display(),
        d.node_count()
    );
    if double {
        let q2: Vec<_> = roots
            .iter()
            .map(|&id| {
                d.tensor(
                    vec![21, 22],
                    vec![Patch::new(id, vec![0, 0]), Patch::new(id, vec![1, 1])],
                )
                .unwrap()
            })
            .collect();
        d.validate().unwrap();
        assert_eq!(d.patch_count(), n + 8);
        let eval = d.evaluate_roots(&q2, &[&x, &y]).unwrap();
        for (a, b) in eval.iter().zip(&values) {
            assert_eq!(*a, *b * (E::ONE + x[20] + y[21]));
        }
        std::fs::write(
            path.with_extension("double.json"),
            serde_json::to_vec(&(&d, &q2)).unwrap(),
        )
        .unwrap();
        println!("explicit Q + Q diagonal patches={}", d.patch_count());
    }
    values
}

fn main() {
    use Mode::*;
    let args: Vec<_> = std::env::args().collect();
    assert!(
        (3..=4).contains(&args.len()),
        "q_spark qblob.s output-dir [--sweep]"
    );
    let (raw, coeffs, double) = extract::from_asm(&args[1]);
    let dir = Path::new(&args[2]);
    std::fs::create_dir_all(dir).unwrap();
    let mut base = Graph::build(&raw, &[(6, 6)], true);
    base.report("6+6", &raw);
    let expected = check(&base, &raw, &coeffs, double, &dir.join("tiles.json"));
    base.prune();
    base.report("6+6 inline", &raw);
    if args.len() == 4 {
        assert_eq!(args[3], "--sweep");
        sweep(&raw);
    }
    let seeds: &[&[Size]] = &[&[(5, 7)], &[(4, 5), (8, 9), (12, 13)], &[(5, 6)], &[(6, 6)]];
    let best = std::thread::scope(|s| {
        let tasks: Vec<_> = seeds
            .iter()
            .map(|&seed| {
                let raw = &raw;
                s.spawn(move || {
                    let mut g = Graph::build(raw, seed, false);
                    g.prune();
                    g.report(&format!("seed {seed:?}"), raw);
                    for mode in [Any, Any, Id, Shape, Any, Id, Shape, Any] {
                        refine(&mut g, mode);
                    }
                    g.report(&format!("nested {seed:?}"), raw);
                    g
                })
            })
            .collect();
        tasks
            .into_iter()
            .map(|t| t.join().unwrap())
            .min_by_key(Graph::count)
            .unwrap()
    });
    assert_eq!(
        check(&best, &raw, &coeffs, double, &dir.join("nested.json")),
        expected
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_tiles_share_across_selectors_and_singletons_inline() {
        let mut raw: Roots = Default::default();
        for (o, v) in raw.iter_mut().enumerate() {
            for x in 0..3 {
                v.push(Edge {
                    x: x + 64 * o as u32,
                    y: 0,
                    id: x,
                });
            }
            v.push(Edge {
                x: 1024,
                y: 10 + o as u32,
                id: 0,
            });
        }
        let mut g = Graph::build(&raw, &[(6, 6)], true);
        assert_eq!(g.count(), 3 + 4 + 4 + 4);
        g.verify(&raw);
        g.prune();
        g.verify(&raw);
        assert_eq!(g.count(), 3 + 4 + 4);
        let (d, _) = materialize(&g, &[(1, 0), (9, 2), (4, 7)]);
        assert_eq!(d.patch_count(), 11);
    }

    #[test]
    fn nested_diagonal_preserves_every_position() {
        let raw: Roots = std::array::from_fn(|o| {
            (0..256)
                .map(|i| Edge {
                    x: i,
                    y: i + 256 * o as u32,
                    id: i % 2,
                })
                .collect()
        });
        let mut g = Graph::build(&raw, &[(6, 6)], true);
        let base = g.count();
        g.prune();
        for mode in [Mode::Any, Mode::Id, Mode::Shape] {
            refine(&mut g, mode);
            g.verify(&raw);
        }
        let (d, _) = materialize(&g, &[(1, 0), (1, 1)]);
        assert!(d.patch_count() < base / 2);
    }
}
