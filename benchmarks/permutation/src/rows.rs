//! Read-only specialization of the Twist v2 cycle check (see README).
//! Fold column coverage into the same sumcheck as virtualization and one-hot.
use om_field::{K, U256, clmul_pairs, mul_pairs};
use om_sumcheck::{
    SumcheckProof, eq_eval, eq_table, interpolate_eval, sumcheck_init, sumcheck_verify,
};
use om_transcript::Transcript;
use rayon::prelude::*;

const MAX: usize = 9; // degree d+1; at most eight chunks
const LABEL: &[u8] = b"rows";
pub type Row<const D: usize> = [[K; 2]; D];
type Nodes = [K; MAX];

pub struct Check<'a, const D: usize> {
    r: &'a [K],
    gamma: K,
    eps: [K; D],
    pub sum: K,
}

impl<'a, const D: usize> Check<'a, D> {
    pub fn new(r: &'a [K], chunks: &[&[K]; D], weight: K, tr: &mut Transcript) -> Self {
        let gamma = tr.challenge_k(b"column");
        let eps = std::array::from_fn(|_| tr.challenge_nonzero_k(b"mirror"));
        let mut sum = weight + gamma;
        for (&e, chunk) in eps.iter().zip(chunks) {
            sum += chunk.iter().fold(e, |v, &x| v * x * (K::ONE + x));
        }
        Self { r, gamma, eps, sum }
    }

    pub fn verify(
        &self,
        p: &SumcheckProof,
        values: &Row<D>,
        tr: &mut Transcript,
    ) -> Option<Vec<K>> {
        let (z, end) = sumcheck_verify(self.sum, self.r.len(), D + 1, p, tr, LABEL).ok()?;
        let eq = eq_eval(self.r, &z);
        let prod = values.iter().fold(K::ONE, |v, p| v * p[0]);
        let dots = values
            .iter()
            .zip(self.eps)
            .fold(K::ZERO, |v, (p, e)| v + e * p[0] * p[1]);
        (end == (eq + self.gamma) * prod + eq * dots).then_some(z)
    }
}

// For a pair X(0), X(1), precompute X(0)..X(d) once. A power-of-two
// offset adds the same multiple of the slope to the whole previous block.
#[inline(always)]
fn line(a: K, b: K, d: usize) -> Nodes {
    let mut out = [K::ZERO; MAX];
    out[0] = a;
    out[1] = b;
    let dx = a + b;
    let mut jump = dx;
    for bit in [2, 4, 8] {
        if bit > d {
            break;
        }
        jump = jump.mul_x();
        for j in 0..bit.min(d + 1 - bit) {
            out[bit + j] = out[j] + jump;
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Pair {
    a: Nodes,
    mirrors: [K; 2],
}
impl Pair {
    #[inline(always)]
    fn new(x: [K; 2], y: [K; 2], d: usize) -> Self {
        Self {
            a: line(x[0], y[0], d),
            mirrors: [x[1], y[1]],
        }
    }
    #[inline(always)]
    fn bind(&self, t: K) -> [K; 2] {
        let p = mul_pairs(
            [self.a[0] + self.a[1], self.mirrors[0] + self.mirrors[1]],
            [t; 2],
        );
        [self.a[0] + p[0], self.mirrors[0] + p[1]]
    }
}

// The product polynomial has degree d. The mirror dot product is
// quadratic regardless of d, so keep just its values at 0, 1 and infinity.
#[derive(Clone, Copy)]
struct Sums {
    raw: Nodes,
    weighted: Nodes,
    dot: [K; 3],
}
impl Sums {
    fn zero() -> Self {
        Self {
            raw: [K::ZERO; MAX],
            weighted: [K::ZERO; MAX],
            dot: [K::ZERO; 3],
        }
    }
    fn add(mut self, b: Self) -> Self {
        for i in 0..MAX {
            self.raw[i] += b.raw[i];
            self.weighted[i] += b.weighted[i];
        }
        for i in 0..3 {
            self.dot[i] += b.dot[i];
        }
        self
    }
    fn eval<const D: usize>(&self, prefix: K, r: K, gamma: K) -> Vec<K> {
        (0..=D + 1)
            .map(|i| {
                let x = K::from_u128(i as u128);
                let at = |a: &Nodes| {
                    if i <= D {
                        a[i]
                    } else {
                        interpolate_eval(&a[..=D], x)
                    }
                };
                let [a, b, c] = self.dot;
                let dot = a + x * (a + b + (x + K::ONE) * c);
                gamma * at(&self.raw) + prefix * (K::ONE + r + x) * (at(&self.weighted) + dot)
            })
            .collect()
    }
}

#[inline(always)]
fn accumulate<const D: usize, const FIRST: bool>(
    pairs: [Pair; D],
    w: K,
    raw: &mut Nodes,
    weighted: &mut [U256; MAX],
    dot: &mut [U256; 3],
) {
    let mut v = pairs[0].a;
    let mut dots = [U256::ZERO; 3];
    for (j, p) in pairs.iter().enumerate() {
        if j != 0 {
            let mut i = 0;
            while i < D {
                let m = mul_pairs([v[i], v[i + 1]], [p.a[i], p.a[i + 1]]);
                v[i] = m[0];
                v[i + 1] = m[1];
                i += 2;
            }
            if i == D {
                v[D] *= p.a[D];
            }
        }
        if FIRST {
            // Each Boolean row is a unit vector. Both endpoint products
            // equal pi; the table also holds the leading coefficient.
            dots[0] += U256::from_k(p.mirrors[0]);
            dots[2] += U256::from_k(p.mirrors[1]);
            continue;
        }
        let m = clmul_pairs([p.a[0], p.a[1]], p.mirrors);
        dots[0] += m[0];
        dots[1] += m[1];
        dots[2] += (p.a[0] + p.a[1]).clmul(p.mirrors[0] + p.mirrors[1]);
    }
    let mut i = 0;
    while i < D {
        let m = clmul_pairs([w; 2], [v[i], v[i + 1]]);
        for j in 0..2 {
            raw[i + j] += v[i + j];
            weighted[i + j] += m[j];
        }
        i += 2;
    }
    if i == D {
        raw[D] += v[D];
        weighted[D] += w.clmul(v[D]);
    }
    if FIRST {
        dot[0] += w.clmul(dots[0].reduce());
        dot[1] = dot[0];
        dot[2] += w.clmul(dots[2].reduce());
        return;
    }
    for i in 0..3 {
        dot[i] += w.clmul(dots[i].reduce());
    }
}

fn round<const D: usize, const FIRST: bool>(
    suffix: &[K],
    get: impl Fn(usize) -> [Pair; D] + Sync,
) -> Sums {
    let h = (suffix.len() / 2).min(8);
    let lo = eq_table(&suffix[..h]);
    let hi = eq_table(&suffix[h..]);
    let block = |b: usize| {
        let mut s = Sums::zero();
        let mut weighted = [U256::ZERO; MAX];
        let mut dot = [U256::ZERO; 3];
        for (j, &w) in lo.iter().enumerate() {
            accumulate::<D, FIRST>(
                get(b * lo.len() + j),
                w,
                &mut s.raw,
                &mut weighted,
                &mut dot,
            );
        }
        for (i, item) in weighted.iter().enumerate().take(D + 1) {
            s.weighted[i] = hi[b] * item.reduce();
        }
        s.dot = dot.map(|v| hi[b] * v.reduce());
        s
    };
    if suffix.len() < 11 {
        (0..hi.len()).map(block).fold(Sums::zero(), Sums::add)
    } else {
        (0..hi.len())
            .into_par_iter()
            .map(block)
            .reduce(Sums::zero, Sums::add)
    }
}

fn collect_rows<const D: usize>(
    n: usize,
    f: impl Fn(usize) -> Row<D> + Sync + Send,
) -> Vec<Row<D>> {
    if n < 2048 {
        (0..n).map(f).collect()
    } else {
        (0..n).into_par_iter().with_min_len(256).map(f).collect()
    }
}

impl<const D: usize> Check<'_, D> {
    pub fn prove(
        &self,
        perm: &[u32],
        chunks: &[&[K]; D],
        tr: &mut Transcript,
    ) -> (SumcheckProof, Vec<K>, Row<D>) {
        let mut shifts = [0; D];
        let mut shift = 0;
        let tables: [Vec<Pair>; D] = std::array::from_fn(|i| {
            shifts[i] = shift;
            shift += chunks[i].len();
            let eq = eq_table(chunks[i]);
            let mask = eq.len() - 1;
            let row = |j: usize| [eq[j], self.eps[i] * eq[mask ^ j]];
            (0..eq.len() * eq.len())
                .map(|j| Pair::new(row(j & mask), row(j / eq.len()), D))
                .collect()
        });
        let first = tables.each_ref().map(|pairs| {
            pairs
                .iter()
                .map(|p| {
                    let [x, y] = p.mirrors;
                    Pair {
                        a: p.a,
                        mirrors: [p.a[0] * x, (p.a[0] + p.a[1]) * (x + y)],
                    }
                })
                .collect::<Vec<_>>()
        });
        let index = |i: usize, j: usize| {
            let bits = chunks[i].len();
            let digit = |k: usize| (perm[k] as usize >> shifts[i]) & ((1 << bits) - 1);
            digit(2 * j) | (digit(2 * j + 1) << bits)
        };
        let mut rows: Vec<Row<D>> = Vec::new();
        let mut prefix = K::ONE;
        let mut z = Vec::new();
        let mut round_msgs = Vec::new();
        let mut claim = self.sum;
        sumcheck_init(tr, LABEL, claim, self.r.len(), D + 1);
        for (k, &r) in self.r.iter().enumerate() {
            let suffix = &self.r[k + 1..];
            let s = if k == 0 {
                round::<D, true>(suffix, |j| std::array::from_fn(|i| first[i][index(i, j)]))
            } else {
                round::<D, false>(suffix, |j| {
                    std::array::from_fn(|i| Pair::new(rows[2 * j][i], rows[2 * j + 1][i], D))
                })
            };
            let ys = s.eval::<D>(prefix, r, self.gamma);
            assert_eq!(ys[0] + ys[1], claim, "row sumcheck mismatch");
            let mut msg = vec![ys[0]];
            msg.extend_from_slice(&ys[2..]);
            tr.absorb_ks(b"rows/msg", &msg);
            let t = tr.challenge_k(b"rows/chal");
            round_msgs.push(msg);
            z.push(t);
            claim = interpolate_eval(&ys, t);
            prefix *= K::ONE + r + t;
            rows = if k == 0 {
                let bound = tables
                    .each_ref()
                    .map(|tab| tab.iter().map(|p| p.bind(t)).collect::<Vec<_>>());
                collect_rows(perm.len() / 2, |j| {
                    std::array::from_fn(|i| bound[i][index(i, j)])
                })
            } else {
                collect_rows(rows.len() / 2, |j| {
                    std::array::from_fn(|i| {
                        let a = rows[2 * j][i];
                        let b = rows[2 * j + 1][i];
                        let m = mul_pairs([a[0] + b[0], a[1] + b[1]], [t; 2]);
                        [a[0] + m[0], a[1] + m[1]]
                    })
                })
            };
        }
        let mut values = rows[0];
        for (v, e) in values.iter_mut().zip(self.eps) {
            v[1] /= e;
        }
        (SumcheckProof { round_msgs }, z, values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optimized_round_agrees_with_dense_polynomial() {
        let mut tr = Transcript::new_default(b"dense");
        let suffix = tr.challenge_ks(b"s", 6);
        let w = eq_table(&suffix);
        let [prefix, r, gamma] = std::array::from_fn(|_| tr.challenge_k(b"c"));
        let rows: Vec<Row<6>> = (0..128)
            .map(|_| std::array::from_fn(|_| std::array::from_fn(|_| tr.challenge_k(b"x"))))
            .collect();
        let ys = round::<6, false>(&suffix, |j| {
            std::array::from_fn(|i| Pair::new(rows[2 * j][i], rows[2 * j + 1][i], 6))
        })
        .eval::<6>(prefix, r, gamma);
        for (k, y) in ys.into_iter().enumerate() {
            let x = K::from_u128(k as u128);
            let mut expected = K::ZERO;
            for (j, pair) in rows.as_chunks::<2>().0.iter().enumerate() {
                let mut product = K::ONE;
                let mut dot = K::ZERO;
                for (a, b) in pair[0].iter().zip(pair[1]) {
                    let at = |i: usize| a[i] + x * (a[i] + b[i]);
                    product *= at(0);
                    dot += at(0) * at(1);
                }
                expected += gamma * product + prefix * (K::ONE + r + x) * w[j] * (product + dot);
            }
            assert_eq!(y, expected);
        }
    }
}
