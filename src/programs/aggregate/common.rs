//! The child's common native/Boolean layer and permutation frontier share
//! challenges with the twelfth chi layer. Coordinates travel in short, typed
//! records so the width of a program tuple never depends on its own gamma list.
#[path = "common/rs64.rs"]
mod rs64;
#[cfg(feature = "prover")]
use super::field::Kernel;
use super::field::{Assembly, Definition};
use super::{
    field::{Builder, Expr, encode, fields, packed, port, sum, table, wires},
    fold::Layout,
    header, keccak, shape,
    transcript::{self, Cursor},
};
use crate::{
    E,
    description::WordSource,
    transcript::{ONE, grinding_bits},
};
use WordSource::Constant as C;

const INIT: usize = transcript::END;
const COUNT: usize = INIT + 1;
const ROW: usize = COUNT + 1;
const BATCH: usize = 16;
const BINARY: usize = ROW + 2;
const QUAD: usize = BINARY + 1;
const PRODUCT_ROUND: usize = QUAD + 1;
const IDLE_ROUND: usize = PRODUCT_ROUND + 1;
pub(super) const END: usize = IDLE_ROUND + 1;
pub(super) const SIZE: u64 = u64::from_le_bytes(*b"RCScsize");
const DEGREE: u64 = u64::from_le_bytes(*b"RCSfdeg1");
const BOUND: u64 = u64::from_le_bytes(*b"RCSbnd02");
pub(super) const TREE: u64 = u64::from_le_bytes(*b"RCSpgkr1");
pub(super) const PARAMETERS: u64 = u64::from_le_bytes(*b"RCSparam");
pub(super) const NEXT: u64 = u64::from_le_bytes(*b"RCSqcurs");
const MAX_Y: usize = 24;
pub(super) fn publish(b: &mut Builder, id: &WordSource, kind: u64, v: &[Expr], send: bool) {
    for (j, list) in v.chunks(8).enumerate() {
        let words = packed(b, list);
        let msg = port(PARAMETERS, &[&[id.clone(), C(kind), C(j as u64)], &words]);
        if send {
            b.left.push(msg);
        } else {
            b.right.push(msg);
        }
    }
}
pub(super) fn parameter(b: &mut Builder, id: &WordSource, kind: u64, len: usize) -> Vec<Expr> {
    let raw = b.advice(2 * len);
    let v = fields(&raw);
    publish(b, id, kind, &v, false);
    v
}
/// Binary representation of the larger permutation side. The last (most
/// significant) unequal bit decides which natural integer is larger.
fn degree_bits(l: Layout) -> usize {
    // One entry, at most u32::MAX ROM rows, and every fixed component
    // contributing at most 2^slots factors to each of its 2^MAX_Y rows.
    (1u128 + (u32::MAX as u128) + ((l.components as u128) << (MAX_Y + l.slots))).ilog2() as usize
        + 1
}
fn fingerprint_grind(b: &mut Builder, totals: &[WordSource], width: usize) -> WordSource {
    let left = b.bits(&totals[0], width);
    let right = b.bits(&totals[1], width);
    let mut choose = Expr::default();
    for (a, c) in left.iter().zip(&right) {
        let different = a.clone().add(c);
        choose = b.select(different, a.clone(), choose);
        choose = Expr::word(&b.base(choose));
    }
    let mut nonzero = Expr::default();
    let mut strength = Expr::default();
    for (j, (l, r)) in left.into_iter().zip(right).enumerate() {
        let bit = b.select(choose.clone(), l, r);
        let exact = grinding_bits(1u128 << j);
        let higher = grinding_bits((1u128 << j) + 1);
        let next = b.select(
            nonzero.clone(),
            Expr::lit(E::new(higher.into(), 0)),
            Expr::lit(E::new(exact.into(), 0)),
        );
        strength = b.select(bit.clone(), next, strength);
        strength = Expr::word(&b.base(strength));
        nonzero = b.select(bit, Expr::lit(ONE), nonzero);
        nonzero = Expr::word(&b.base(nonzero));
    }
    b.base(strength)
}
fn count(l: Layout) -> Definition {
    let mut b = Builder::new(8, 2);
    let w = wires(0, 8);
    b.right.push(port(shape::POPULATION, &[&w[..6]]));
    b.right.push(port(DEGREE, &[&w[..2], &w[6..]]));
    let next = b.increment(&w[1]);
    b.unsigned(&w[2], MAX_Y + 1);
    let width = degree_bits(l);
    assert!(MAX_Y + l.slots < width);
    let mut totals = w[6..].to_vec();
    for (side, total) in totals.iter_mut().enumerate() {
        b.scoped("common.degree", |b| {
            for (i, bit) in b.bits(&w[4 + side], l.slots + 1).into_iter().enumerate() {
                // Shifting a bounded count by i stays below the field degree.
                let shifted = Expr::word(&w[2]).scale(E::new(1 << i, 0));
                let part = b.base_product(bit, shifted, width);
                *total = b.add_width(total, &part, width);
            }
        });
    }
    b.left.push(port(DEGREE, &[&[w[0].clone(), next], &totals]));
    b.finish(None, totals)
}

// A single set of permutation challenges serves a run of adjacent public
// tuples. The counter ties each factor to exactly one translated row.
fn rows(count: usize) -> Definition {
    let n = 2 + 8 * count + 2 * 12;
    let mut b = Builder::new(n, 2);
    let w = wires(0, n);
    let (data, params) = w.split_at(2 + 8 * count);
    let g = fields(params);
    let mut acc = g[11].clone();
    let mut index = w[1].clone();
    // Fingerprint the exact caller tuple. Standalone XMSS uses [0, ENTRY,
    // claim...], while an aggregate exposes [2, row_index, claim...].
    let tag = if super::DIRECT {
        g[0].clone()
            .add(&g[2].clone().scale(E::new(super::ENTRY.into(), 0)))
    } else {
        g[0].clone().add(&g[1].clone().scale(E::new(2, 0)))
    };
    b.right.push(port(BOUND, &[&w[..2], params]));
    for row in data[2..].chunks_exact(8) {
        (acc, index) = b.scoped("common.row", |b| {
            b.right.push(port(
                header::BOUNDARY,
                &[&[w[0].clone(), C(2), index.clone()], row],
            ));
            let mut hash = tag.clone();
            if !super::DIRECT {
                hash = hash.add(&b.mul(Expr::word(&index), g[2].clone()));
            }
            for (v, weight) in row.iter().zip(&g[3..11]) {
                hash = hash.add(&b.mul(Expr::word(v), weight.clone()));
            }
            (b.mul(hash, acc), b.increment(&index))
        });
    }
    let result = b.field(acc);
    b.left.push(port(
        BOUND,
        &[&[w[0].clone(), index], &params[..22], &result],
    ));
    b.finish(None, result)
}
fn local_query(b: &mut Builder, cur: &mut Cursor, l: Layout, yy: &[Expr]) -> Vec<Expr> {
    let bits = b.base(encode(yy, |i| {
        u64::from(grinding_bits((l.a + i + l.z) as u128))
    }));
    let mut p = vec![cur.io(b, Expr::lit(ONE), false, bits)];
    p.extend((1..l.a).map(|_| cur.sample(b, 0)));
    p.extend((0..MAX_Y).map(|j| cur.io(b, sum(&yy[j + 1..]), false, C(0))));
    p.extend((0..l.z).map(|_| cur.sample(b, 0)));
    p
}
fn init(l: Layout) -> Definition {
    let mut b = Builder::new(4, 5);
    let w = wires(0, 4); // child,D,y,Keccak count
    b.right.push(port(SIZE, &[&w]));
    b.right.push(port(
        transcript::BEGIN,
        &[&[w[0].clone(), w[3].clone(), C(0)]],
    ));
    let mut cur = Cursor {
        child: w[0].clone(),
        at: C(0),
    };
    let yy = table(&mut b, &w[2], 5);
    let tau = local_query(&mut b, &mut cur, l, &yy);
    publish(&mut b, &w[0], 0, &tau, true);
    let q = local_query(&mut b, &mut cur, l, &yy);
    publish(&mut b, &w[0], 1, &q, true);
    let (mu, bit) = rs64::read(&mut b, &mut cur);
    publish(&mut b, &w[0], 2, &[mu, vec![bit]].concat(), true);
    let public = b.advice(if super::DIRECT {
        1
    } else {
        5 + 2 * (l.tensor() + 24)
    });
    b.right
        .push(port(header::BOUNDARY, &[&[w[0].clone(), C(0)], &public]));
    let degree = b.advice(2); // final natural sums on the two permutation sides
    let base = if super::DIRECT {
        public[0].clone()
    } else {
        b.increment(&public[0])
    };
    b.left
        .push(port(DEGREE, &[&[w[0].clone(), C(0), base, C(0)]]));
    b.right.push(port(
        DEGREE,
        &[&[w[0].clone(), C(l.components as u64)], &degree[..2]],
    ));
    let strength = fingerprint_grind(&mut b, &degree, degree_bits(l));
    let mut gamma = vec![cur.io(&mut b, Expr::lit(ONE), false, strength)];
    gamma.extend((1..l.gamma).map(|_| cur.sample(&mut b, 0)));
    publish(&mut b, &w[0], 3, &gamma, true);
    let beta = cur.sample(&mut b, 0);
    publish(&mut b, &w[0], 4, std::slice::from_ref(&beta), true);
    let roots = [cur.read(&mut b), cur.read(&mut b)];
    let begin = if super::DIRECT {
        roots[0].clone()
    } else {
        // The entry is [0, ENTRY, n, key, openings...].
        let mut external = beta
            .clone()
            .add(&gamma[1].clone().scale(E::new(super::ENTRY.into(), 0)));
        for (a, g) in public.iter().zip(&gamma[2..]) {
            external = external.add(&b.mul(Expr::word(a), g.clone()));
        }
        b.mul(roots[0].clone(), external)
    };
    let coeff = packed(&mut b, &[vec![beta], gamma[..10].to_vec()].concat());
    let begin = b.field(begin);
    let end = b.field(roots[1].clone());
    b.left
        .push(port(BOUND, &[&[w[0].clone(), C(0)], &coeff, &begin]));
    b.right.push(port(
        BOUND,
        &[&[w[0].clone(), public[0].clone()], &coeff, &end],
    ));
    let vars = b.base(encode(&yy, |v| (v + l.z + l.slots - 1) as u64));
    let max = MAX_Y + l.z + l.slots - 1;
    let roots = packed(&mut b, &roots);
    b.left.push(port(
        TREE,
        &[
            &[w[0].clone(), vars, C(0), cur.at.clone()],
            &vec![C(0); 2 * max],
            &roots,
        ],
    ));
    b.left.push(port(NEXT, &[&w, &[C(0)]]));
    b.finish(None, [vec![cur.at], roots].concat())
}
fn prod_round(active: bool) -> Definition {
    // The caller binds activity in the target ID. An idle coordinate preserves the claim and cursor.
    let mut b = Builder::new(6, 5);
    let w = wires(0, 6);
    if !active {
        return b.finish(
            Some(IDLE_ROUND),
            [vec![w[1].clone(), C(0), C(0)], w[4..].to_vec()].concat(),
        );
    }
    let mut cur = Cursor {
        child: w[0].clone(),
        at: w[1].clone(),
    };
    let tail = (0..4).map(|_| cur.read(&mut b)).collect::<Vec<_>>();
    let r = cur.sample(&mut b, 0);
    let q = Expr::pair(&w[2..4]);
    let old = Expr::pair(&w[4..]);
    let c = b.mul(q, sum(&tail)).add(&old);
    let val = keccak::poly(&mut b, &[vec![c], tail].concat(), &r);
    let out = [vec![cur.at], b.field(r), b.field(val)].concat();
    b.finish(Some(PRODUCT_ROUND), out)
}
fn layer(l: Layout, k: usize) -> Definition {
    let max = MAX_Y + l.z + l.slots - 1;
    let n = 4 + 2 * max + 4;
    let mut b = Builder::new(n, 1 + 2 * max + 4);
    let w = wires(0, n);
    b.right.push(port(TREE, &[&w]));
    let remaining = table(&mut b, &w[1], 6);
    let it = table(&mut b, &w[2], 6);
    b.zero(sum(&remaining[..k]));
    b.zero(sum(&remaining[max + 1..]));
    b.zero(sum(&it[max - k + 1..]));
    b.zero(sum(&(0..64)
        .filter(|i| i % 2 != k % 2)
        .map(|i| remaining[i].clone())
        .collect::<Vec<_>>()));
    if k == 1 {
        b.zero(Expr::word(&w[2]));
    }
    let mut cur = Cursor {
        child: w[0].clone(),
        at: w[3].clone(),
    };
    let bta = cur.sample(&mut b, 0);
    let vals = fields(&w[n - 4..]);
    let mut check = b.mul(bta.clone(), vals[1].clone()).add(&vals[0]);
    let mut p = vec![];
    if k == 2 {
        for j in 0..max - k {
            let target = b.base(
                sum(&it[j + 1..])
                    .scale(E::new((IDLE_ROUND ^ PRODUCT_ROUND) as u64, 0))
                    .add(&Expr::lit(E::new(IDLE_ROUND as u64, 0))),
            );
            let ep = &w[4 + 2 * j..6 + 2 * j];
            let co = b.field(check);
            let call = b.call(
                target,
                [vec![w[0].clone(), cur.at], ep.to_vec(), co].concat(),
                5,
            );
            cur.at = call[0].clone();
            p.push(Expr::pair(&call[1..3]));
            check = Expr::pair(&call[3..]);
        }
    } else {
        p.resize(max - k, Expr::default());
    }
    let children: [Vec<Expr>; 2] =
        std::array::from_fn(|_| (0..(1 << k)).map(|_| cur.read(&mut b)).collect());
    let [left, right] = children.clone().map(|a| b.product(a));
    b.assert_product(bta, right, left.add(&check));
    // step * 2 <= 4 for the private selection query, so it takes no grind.
    let y = (0..k).map(|_| cur.sample(&mut b, 0)).collect::<Vec<_>>();
    let ee = b.eq_table(&y);
    let v = children.map(|x| b.dot(&x, &ee));
    let p = packed(&mut b, &[y, p].concat());
    let v = packed(&mut b, &v);
    let rem = b.base(encode(&remaining, |i| i.saturating_sub(k) as u64));
    let dim = b.base(encode(&it, |i| (i + k) as u64));
    let result = [vec![cur.at.clone()], p, v].concat();
    b.left
        .push(port(TREE, &[&[w[0].clone(), rem, dim], &result]));
    b.finish(None, result)
}
pub(super) struct Phases {
    #[cfg(feature = "prover")]
    plans: Vec<Kernel>,
    #[cfg(feature = "prover")]
    l: Layout,
}
impl Phases {
    pub fn build(p: &mut Assembly, l: Layout) -> Self {
        assert_eq!(p.len(), INIT);

        let plans = vec![
            p.add("common.init", init(l)),
            p.add("common.count", count(l)),
            p.add("common.row", rows(1)),
            p.add("common.rows", rows(BATCH)),
            p.add("common.layer1", layer(l, 1)),
            p.add("common.layer2", layer(l, 2)),
            p.add("common.product_active", prod_round(true)),
            p.add("common.product_inactive", prod_round(false)),
        ];
        #[cfg(not(feature = "prover"))]
        let _ = plans;
        Self {
            #[cfg(feature = "prover")]
            plans,
            #[cfg(feature = "prover")]
            l,
        }
    }
}
#[cfg(feature = "prover")]
impl Phases {
    pub fn frames(
        &self,
        frames: &mut [Vec<Vec<u64>>],
        id: usize,
        node: &super::NodeProof,
        meta: &[crate::verifier::Component],
        t: &mut transcript::Tape,
    ) -> crate::Result<(Vec<u64>, [Vec<u64>; 5])> {
        use super::field::Request;
        use crate::{Error, Result, transcript::ZERO};
        let h = &node.header;
        let s = &node.statement;
        let child = id as u64;
        let y = h.instance_bits as u64;
        let k = s.counts[crate::programs::ranges::PERM] as u64;
        let mut degrees = [s.left.len() as u64, 0];
        for (i, (c, &n)) in meta.iter().zip(&s.counts).enumerate() {
            let lr = c.slots.map(u64::from);
            let args = [
                child,
                i as u64,
                u64::from(n),
                y,
                lr[0],
                lr[1],
                degrees[0],
                degrees[1],
            ];
            let (f, _) = self.plans[1].run(&args, &[], |_, _| unreachable!())?;
            f.emit(COUNT, frames);
            for j in 0..2 {
                degrees[j] += lr[j] * u64::from(n);
            }
        }
        let args = [child, h.word_bits as u64, y, k];
        let advice = [
            if super::DIRECT {
                vec![s.left.len() as u64]
            } else {
                s.left[0][2..].to_vec()
            },
            degrees.to_vec(),
        ]
        .concat();
        let mut samples = Vec::new();
        let (f, root) = self.plans[0].run_io(&args, &advice, |req| match req {
            Request::Event {
                current,
                observe,
                bits,
            } => {
                let r = t.event(current, observe, bits)?;
                if !observe {
                    samples.push(E::new(r[1], r[2]));
                }
                Ok(r)
            }
            Request::Call(_, _) => unreachable!(),
        })?;
        let receipts = self.plans[0].receipts(PARAMETERS, &f);
        let params = std::array::from_fn(|i| {
            receipts
                .iter()
                .filter(|v| v[1] == i as u64)
                .flat_map(|v| v[3..].iter().copied())
                .collect()
        });
        f.emit(INIT, frames);
        let beta = samples.pop().unwrap();
        let gamma = &samples[samples.len() - self.l.gamma..];
        let all = |a: &[E]| a.iter().flat_map(|e| [e.c0, e.c1]).collect::<Vec<_>>();
        let mut val = if super::DIRECT {
            E::new(root[1], root[2])
        } else {
            s.left[0]
                .iter()
                .zip(gamma)
                .fold(beta, |a, (&w, &g)| a + g * E::new(w, 0))
                * E::new(root[1], root[2])
        };
        let coeff = all(&[vec![beta], gamma[..10].to_vec()].concat());
        let mut pos = 0;
        let cells = &s.left[usize::from(!super::DIRECT)..];
        while pos < cells.len() {
            let many = cells.len() - pos >= BATCH;
            let count = if many { BATCH } else { 1 };
            let plan = ROW + usize::from(many);
            let args = [child, pos as u64]
                .into_iter()
                .chain(
                    cells[pos..pos + count]
                        .iter()
                        .flat_map(|c| c[2..].iter().copied()),
                )
                .chain(coeff.iter().copied())
                .chain([val.c0, val.c1])
                .collect::<Vec<_>>();
            let (f, v) = self.plans[plan - INIT].run(&args, &[], |_, _| unreachable!())?;
            f.emit(plan, frames);
            val = E::new(v[0], v[1]);
            pos += count;
        }
        if val != E::new(root[3], root[4]) {
            return Err(Error::Reduction("child public permutation boundary"));
        }
        let max = MAX_Y + self.l.z + self.l.slots - 1;
        let mut state = [vec![root[0]], all(&vec![ZERO; max]), root[1..].to_vec()].concat();
        let mut rem = y as usize + self.l.z + self.l.slots - 1;
        let mut dim = 0;
        while rem != 0 {
            let step = if rem % 2 == 1 { 1 } else { 2 };
            let args = [vec![child, rem as u64, dim as u64], state].concat();
            let mut solve = |req: Request<'_>| -> Result<Vec<u64>> {
                match req {
                    Request::Event {
                        current,
                        observe,
                        bits,
                    } => t.event(current, observe, bits),
                    Request::Call(id, w) => {
                        if !matches!(id, PRODUCT_ROUND | IDLE_ROUND) {
                            return Err(Error::Reduction("unexpected product-round call"));
                        }
                        let (f, v) = self.plans[id - INIT].run_io(w, &[], |r| match r {
                            Request::Event {
                                current,
                                observe,
                                bits,
                            } => t.event(current, observe, bits),
                            _ => unreachable!(),
                        })?;
                        f.emit(id, frames);
                        Ok(v)
                    }
                }
            };
            let (f, result) =
                self.plans[BINARY - INIT + step - 1].run_io(&args, &[], &mut solve)?;
            f.emit(BINARY + step - 1, frames);
            state = result;
            dim += step;
            rem -= step;
        }
        Ok((state, params))
    }
}
