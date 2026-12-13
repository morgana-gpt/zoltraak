use crate::rows::{Check, Row};
use lean_grandproduct::{self as gp, GrandProductProof, Leaves};
use om_field::{K, U256};
use om_mosaic::{BatchProof, Claim, Layout, batch_prove_packed, batch_verify, compute_layout};
use om_pcs::{BitPCS, BitProof, Commitment, ligerito::make_params};
use om_sumcheck::{
    PackedBits, SumcheckProof, eq_table, sumcheck_prove_mul2_generated_first, sumcheck_verify,
};
use om_transcript::Transcript;
use rayon::prelude::*;
use std::time::Instant;

pub struct Input {
    pub a: Vec<u64>,
    pub b: Vec<u64>,
    pub perm: Vec<u32>,
}

fn field(x: u64) -> K {
    K::from_u128(x.into())
}

// x^j is the weight of bit j of a word. Factor those 64 weights as
// factor * eq(point, j), with low coordinates first.
fn word(id: i64, z: &[K], value: K) -> Claim {
    use std::sync::OnceLock;
    static ENCODING: OnceLock<(Vec<K>, K)> = OnceLock::new();
    let (mut point, inv) = ENCODING
        .get_or_init(|| {
            let mut x = K::X;
            let mut f = K::ONE;
            let mut p = Vec::new();
            for _ in 0..6 {
                f *= x + K::ONE;
                p.push(x / (x + K::ONE));
                x = x.square();
            }
            (p, K::ONE / f)
        })
        .clone();
    point.extend_from_slice(z);
    Claim {
        comp_id: id,
        point,
        value: value * inv,
    }
}

// Outside the timers. The incoming claim is given to both protocols.
pub fn eval(b: &[u64], r: &[K]) -> K {
    let h = r.len() / 2;
    let lo = eq_table(&r[..h]);
    let hi = eq_table(&r[h..]);
    b.par_chunks_exact(lo.len())
        .zip(hi)
        .map(|(row, w)| {
            w * row
                .iter()
                .zip(&lo)
                .fold(U256::ZERO, |v, (&a, &e)| v + field(a).clmul(e))
                .reduce()
        })
        .reduce(|| K::ZERO, |a, b| a + b)
}

pub struct Setup<const D: usize> {
    pub bits: [usize; D],
    n: usize,
    pub layout: Layout,
    pcs: BitPCS,
    pub fingerprints: usize, // 0 means Twist
}

struct Twist<const D: usize> {
    read: SumcheckProof,
    a: K,
    weight: K,
    rows: SumcheckProof,
    values: Row<D>,
}
enum Argument<const D: usize> {
    Sparse(Twist<D>),
    Grand(Vec<GrandProductProof>),
}

pub struct Proof<const D: usize> {
    cm: Commitment,
    arg: Argument<D>,
    batch: BatchProof,
    opening: BitProof,
}
impl<const D: usize> Proof<D> {
    pub fn bytes(&self) -> usize {
        let count = |s: &SumcheckProof| s.round_msgs.iter().map(Vec::len).sum::<usize>();
        let iop = match &self.arg {
            Argument::Sparse(p) => count(&p.read) + count(&p.rows) + 2 + 2 * D,
            Argument::Grand(ps) => ps
                .iter()
                .map(|p| {
                    2 + p
                        .layers
                        .iter()
                        .map(|l| {
                            4 * l.rounds.len() + l.children.iter().map(Vec::len).sum::<usize>()
                        })
                        .sum::<usize>()
                })
                .sum(),
        };
        let (rs, lig) = &self.opening;
        self.cm.root.len()
            + lig.to_bytes().len()
            + 16 * (iop + count(&self.batch.sumcheck) + 1 + rs.s.len() + count(&rs.sumcheck))
    }
}

fn chunks<const D: usize>(bits: [usize; D], mut z: &[K]) -> [&[K]; D] {
    bits.map(|b| {
        let (l, h) = z.split_at(b);
        z = h;
        l
    })
}

fn sparse_claims<const D: usize>(
    z: &[K],
    a: K,
    parts: [&[K]; D],
    t: &[K],
    v: &Row<D>,
) -> Vec<Claim> {
    let mut claims = vec![word(0, z, a)];
    for (i, part) in parts.iter().enumerate() {
        for (mirror, &value) in v[i].iter().enumerate() {
            let mut point = part
                .iter()
                .map(|&x| if mirror == 0 { x } else { x + K::ONE })
                .collect::<Vec<_>>();
            point.extend_from_slice(t);
            claims.push(Claim {
                comp_id: 1 + i as i64,
                point,
                value,
            });
        }
    }
    claims
}
fn gp_claims(leaves: gp::LeafClaims, shift: K) -> [Claim; 2] {
    [0, 1].map(|i| word(i as i64, &leaves.point, leaves.values[i] + shift))
}

fn weight_table(perm: &[u32], r: &[K]) -> Vec<K> {
    let h = r.len() / 2;
    let lo = eq_table(&r[..h]);
    let hi = eq_table(&r[h..]);
    // For a permutation the weighted histogram has exactly one
    // contribution per bucket. Scatter compact indices, then generate
    // field values in parallel with sequential writes and cache-hot LUTs.
    let mut inverse = vec![u32::MAX; perm.len()];
    for (i, &j) in perm.iter().enumerate() {
        inverse[j as usize] = i as u32;
    }
    inverse
        .par_iter()
        .with_min_len(512)
        .map(|&i| {
            assert_ne!(i, u32::MAX, "not a permutation");
            let i = i as usize;
            lo[i & (lo.len() - 1)] * hi[i >> h]
        })
        .collect()
}

pub struct Timing {
    pub pack: f64,
    pub commit: f64,
    pub reduction: f64,
    pub rows: f64,
    pub mosaic: f64,
    pub open: f64,
    pub total: f64,
}
pub fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

impl<const D: usize> Setup<D> {
    pub fn new(n: usize, fingerprints: usize) -> Self {
        let bits = std::array::from_fn(|i| n / D + usize::from(i < n % D));
        assert!(D >= 2 && D <= 8 && bits[0] <= 6 && bits[D - 1] > 0);
        let mut components = vec![(0, n + 6)];
        if fingerprints == 0 {
            for (i, b) in bits.iter().enumerate() {
                components.push((i as i64 + 1, n + b));
            }
        } else {
            components.push((1, n + 6));
        }
        let layout = compute_layout(&components, 14);
        let pcs = BitPCS::new(make_params(layout.ell - 7, "provable-120", 2));
        Self {
            bits,
            n,
            layout,
            pcs,
            fingerprints,
        }
    }
    fn transcript(&self) -> Transcript {
        let mut tr = Transcript::new_default(b"permutation/v1");
        tr.absorb_bytes(b"shape", &[self.n as u8, self.fingerprints as u8]);
        if self.fingerprints == 0 {
            tr.absorb_bytes(b"chunks", &self.bits.map(|x| x as u8));
        }
        tr
    }

    // Place one-hot chunks directly in the packed commitment allocation.
    fn pack(&self, input: &Input) -> PackedBits {
        let mut g = PackedBits::zero(1 << self.layout.ell);
        for p in &self.layout.placements {
            let start = p.offset / 64;
            let words = &mut g.words_mut()[start..start + (1 << (p.log_size - 6))];
            if p.comp_id == 0 {
                words.copy_from_slice(&input.a);
            } else if self.fingerprints != 0 {
                words.copy_from_slice(&input.b);
            } else {
                let i = p.comp_id as usize - 1;
                let shift = self.bits[..i].iter().sum::<usize>();
                let width = 1usize << self.bits[i];
                let per = 64 / width;
                words
                    .par_iter_mut()
                    .with_min_len(256)
                    .zip(input.perm.par_chunks_exact(per))
                    .for_each(|(dst, group)| {
                        let mut packed = 0;
                        for (j, &addr) in group.iter().enumerate() {
                            let digit = ((addr as usize) >> shift) & (width - 1);
                            packed |= 1u64 << (width * j + digit);
                        }
                        *dst = packed;
                    });
            }
        }
        g
    }

    pub fn prove(&self, input: &Input) -> (Proof<D>, Vec<K>, K, Timing) {
        let mut tr = self.transcript();
        let start = Instant::now();
        let g = self.pack(input);
        let pack = ms(start);
        let tick = Instant::now();
        let (cm, state) = self.pcs.commit_packed(&g, &mut tr);
        let r = tr.challenge_ks(b"target", self.n);
        let commit = ms(tick);
        let before = ms(start);
        let y = eval(&input.b, &r);
        let resume = Instant::now();
        tr.absorb_k(b"value", y);
        let (arg, claims, reduction, rows) = if self.fingerprints == 0 {
            let weights = weight_table(&input.perm, &r);
            let (read, z, v) = sumcheck_prove_mul2_generated_first(
                y,
                input.a.len(),
                |j| field(input.a[j]),
                weights,
                &mut tr,
                b"read",
            );
            tr.absorb_ks(b"end", &v);
            let parts = chunks(self.bits, &z);
            let check = Check::new(&r, &parts, v[1], &mut tr);
            let reduction = ms(resume);
            let tick = Instant::now();
            let (rows, t, values) = check.prove(&input.perm, &parts, &mut tr);
            let claims = sparse_claims(&z, v[0], parts, &t, &values);
            (
                Argument::Sparse(Twist {
                    read,
                    a: v[0],
                    weight: v[1],
                    rows,
                    values,
                }),
                claims,
                reduction,
                ms(tick),
            )
        } else {
            let mut proofs = Vec::new();
            let mut claims = vec![word(1, &r, y)];
            for _ in 0..self.fingerprints {
                let shift = tr.challenge_k(b"shift");
                let leaves = Leaves::from_fn_pair(input.a.len(), vec![], |i| {
                    [field(input.a[i]) + shift, field(input.b[i]) + shift]
                })
                .unwrap();
                let (p, end) = gp::prove(self.n, leaves, &mut tr, b"product").unwrap();
                claims.extend(gp_claims(end, shift));
                proofs.push(p);
            }
            (Argument::Grand(proofs), claims, ms(resume), 0.)
        };
        let tick = Instant::now();
        let (batch, q, v) = batch_prove_packed(&self.layout, &claims, &g, &mut tr);
        let mosaic = ms(tick);
        let tick = Instant::now();
        let (opened, opening) = self.pcs.open_packed(state, &g, &q, &mut tr);
        assert_eq!(opened, v);
        let open = ms(tick);
        let total = before + ms(resume);
        (
            Proof {
                cm,
                arg,
                batch,
                opening,
            },
            r,
            y,
            Timing {
                pack,
                commit,
                reduction,
                rows,
                mosaic,
                open,
                total,
            },
        )
    }

    pub fn verify(&self, p: &Proof<D>, r: &[K], y: K) -> bool {
        self.verify_inner(p, r, y).is_some()
    }
    fn verify_inner(&self, p: &Proof<D>, r: &[K], y: K) -> Option<()> {
        if p.cm.n != self.layout.ell - 7 || p.cm.root.len() != 32 {
            return None;
        }
        let mut tr = self.transcript();
        self.pcs.absorb_commitment(&p.cm, &mut tr);
        if tr.challenge_ks(b"target", self.n) != r {
            return None;
        }
        tr.absorb_k(b"value", y);
        let claims = match &p.arg {
            Argument::Sparse(s) if self.fingerprints == 0 => {
                let (z, v) = sumcheck_verify(y, self.n, 2, &s.read, &mut tr, b"read").ok()?;
                if s.a * s.weight != v {
                    return None;
                }
                tr.absorb_ks(b"end", &[s.a, s.weight]);
                let parts = chunks(self.bits, &z);
                let check = Check::new(r, &parts, s.weight, &mut tr);
                let t = check.verify(&s.rows, &s.values, &mut tr)?;
                sparse_claims(&z, s.a, parts, &t, &s.values)
            }
            Argument::Grand(ps) if self.fingerprints > 0 && ps.len() == self.fingerprints => {
                let mut claims = vec![word(1, r, y)];
                for g in ps {
                    if g.roots[0] != g.roots[1] {
                        return None;
                    }
                    let shift = tr.challenge_k(b"shift");
                    claims.extend(gp_claims(
                        gp::verify(self.n, g, &mut tr, b"product").ok()?,
                        shift,
                    ));
                }
                claims
            }
            _ => return None,
        };
        let (q, v) = batch_verify(&self.layout, &claims, &p.batch, &mut tr).ok()?;
        self.pcs.verify(&p.cm, &q, v, &p.opening, &mut tr).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn packed_word_matches_literal_bits() {
        let x = fixture(9, 42);
        let bits = PackedBits::from_words(x.a.clone(), 64 * x.a.len());
        let r = Transcript::new_default(b"test").challenge_ks(b"r", 9);
        let claim = word(0, &r, eval(&x.a, &r));
        assert_eq!(
            om_sumcheck::mle_eval_packed(&bits, &claim.point),
            claim.value
        );
    }

    #[test]
    fn verified_end_to_end_and_tampering() {
        let mut x = fixture(12, 7);
        x.a.fill(4);
        x.a[0] = 12;
        x.b = x.perm.iter().map(|&i| x.a[i as usize]).collect();
        for fp in 0..=2 {
            let setup = Setup::<3>::new(12, fp);
            let (mut p, r, y, _) = setup.prove(&x);
            assert!(setup.verify(&p, &r, y));
            assert!(!setup.verify(&p, &r, y + K::ONE));
            p.batch.v_g += K::ONE;
            assert!(!setup.verify(&p, &r, y));
            p.batch.v_g += K::ONE;
            match &mut p.arg {
                Argument::Sparse(s) => s.values[1][1] += K::ONE,
                Argument::Grand(gs) => gs[0].roots[0] += K::ONE,
            }
            assert!(!setup.verify(&p, &r, y));
        }
    }

    #[test]
    fn honest_grand_product_rejects_changed_multiset() {
        let mut x = fixture(12, 0);
        x.b[2] ^= 1;
        let s = Setup::<4>::new(12, 1);
        let (p, r, y, _) = s.prove(&x);
        assert!(!s.verify(&p, &r, y));
    }

    #[test]
    fn coverage_detects_repeated_address_even_with_equal_values() {
        let mut x = fixture(12, 99);
        x.perm[1] = x.perm[0];
        x.a.fill(1);
        x.b.fill(1);
        let mut tr = Transcript::new_default(b"test");
        let r = tr.challenge_ks(b"r", 12);
        let z = tr.challenge_ks(b"z", 12);
        let parts = chunks([4; 3], &z);
        let addr = eq_table(&z);
        let weight = x
            .perm
            .iter()
            .zip(eq_table(&r))
            .fold(K::ZERO, |s, (&j, w)| s + addr[j as usize] * w);
        let honest = Check::new(&r, &parts, weight, &mut tr.clone());
        let mut forged = Check::new(&r, &parts, weight, &mut tr.clone());
        // Prove the sum for the actual (invalid) column total. It cannot
        // verify under the prescribed unit-column claim.
        let mut prover = tr.clone();
        let gamma = prover.challenge_k(b"column");
        for _ in 0..3 {
            prover.challenge_nonzero_k(b"mirror");
        }
        let address_weights = eq_table(&z);
        let coverage = x
            .perm
            .iter()
            .fold(K::ZERO, |v, &j| v + address_weights[j as usize]);
        assert_ne!(coverage, K::ONE);
        forged.sum += gamma * (coverage + K::ONE);
        let mut verifier = prover.clone();
        let (p, _, values) = forged.prove(&x.perm, &parts, &mut prover);
        assert!(honest.verify(&p, &values, &mut verifier).is_none());
    }
}
