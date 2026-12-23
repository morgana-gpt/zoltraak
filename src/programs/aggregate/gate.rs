//! Shared base round, the packed Boolean rows, and the contraction
//! of the eight public channels into one fresh claim on the program tensor.
#[cfg(feature = "prover")]
use super::field::Kernel;
use super::field::{Assembly, Definition};
use super::{
    common::{self, parameter, publish},
    field::{Builder, Expr, encode, fields, packed, port, sum, table, wires},
    fold::{self, Layout},
    keccak,
    transcript::Cursor,
};
use crate::{
    description::WordSource,
    transcript::{ONE, grinding_bits},
    verifier::{accumulation::FOLD_RECORD, rs64},
};
use WordSource::Constant as C;
use leanvm_verifier::keccak::PRODUCT_BITS;
const ROOT: usize = common::END;
const AXIS: usize = ROOT + 1;
const SUPPORT: usize = AXIS + 1;
pub(super) const COORD: usize = SUPPORT + 1;
pub(super) const END: usize = COORD + 1;
pub(super) const COUNTS: u64 = u64::from_le_bytes(*b"RCSpop03");
pub(super) const CLOSE: u64 = u64::from_le_bytes(*b"RCSclose");
const Y: usize = 24;
/// The first Keccak pack follows this many shared instance rounds.
pub(super) const BEFORE_KECCAK: usize = 4;
/// One compressed quadratic coordinate is shared by the tensor contraction,
/// bit-domain tiling, and the terminal WHIR sumcheck.
pub(super) fn poly2(b: &mut Builder, cur: &mut Cursor, claim: Expr, on: Expr) -> (Expr, Expr) {
    let flag = b.base(on);
    let inputs = [
        vec![cur.child.clone(), cur.at.clone(), flag],
        b.field(claim),
    ]
    .concat();
    let out = b.call(C(COORD as u64), inputs, 5);
    cur.at = out[0].clone();
    (Expr::pair(&out[1..3]), Expr::pair(&out[3..]))
}
fn coordinate() -> Definition {
    let mut b = Builder::new(5, 5);
    let w = wires(0, 5);
    let mut cur = Cursor {
        child: w[0].clone(),
        at: w[1].clone(),
    };
    let on = Expr::word(&w[2]);
    let claim = Expr::pair(&w[3..]);
    let a = cur.io(&mut b, on.clone(), true, C(0));
    let c = cur.io(&mut b, on.clone(), true, C(0));
    let r = cur.io(&mut b, on.clone(), false, C(0));
    let next = keccak::poly(&mut b, &[a, claim.clone().add(&c), c], &r);
    let claim = b.select(on, next, claim);
    let result = [vec![cur.at], b.field(claim), b.field(r)].concat();
    b.finish(Some(COORD), result)
}
fn ordinary(b: &mut Builder, cur: &mut Cursor, on: &Expr, v: &Expr, degree: usize) -> Vec<Expr> {
    let c = cur.io(b, on.clone(), true, C(0));
    let tail = (1..degree)
        .map(|_| cur.io(b, on.clone(), true, C(0)))
        .collect::<Vec<_>>();
    [vec![c, v.clone().add(&sum(&tail))], tail].concat()
}
fn axis() -> Definition {
    // native, Boolean, product, Keccak pack/wire messages, draw flag
    let mut b = Builder::new(14, 15);
    let w = wires(0, 14);
    let mut cur = Cursor {
        child: w[0].clone(),
        at: w[1].clone(),
    };
    let flags = w[2..8].iter().map(Expr::word).collect::<Vec<_>>();
    let orig = fields(&w[8..]);
    let ps = (0..3)
        .map(|i| ordinary(&mut b, &mut cur, &flags[i], &orig[i], 3))
        .collect::<Vec<_>>();
    let both = flags[3].clone().add(&flags[4]);
    let mut k = vec![
        cur.io(&mut b, both.clone(), true, C(0)),
        cur.io(&mut b, both, true, C(0)),
        cur.io(&mut b, flags[4].clone(), true, C(0)),
    ];
    let r = cur.io(&mut b, flags[5].clone(), false, C(0));
    let vals = (0..3)
        .map(|i| {
            let next = keccak::poly(&mut b, &ps[i], &r);
            b.select(flags[i].clone(), next, orig[i].clone())
        })
        .collect::<Vec<_>>();
    k.push(r);
    let result = [vec![cur.at], packed(&mut b, &vals), packed(&mut b, &k)].concat();
    b.finish(Some(AXIS), result)
}
fn support(l: Layout) -> Definition {
    // child,index,y-width,then padded y,slot,common z,linear z
    let n = 3 + 2 * (Y + l.slots + 2 * l.z);
    let mut b = Builder::new(n, 6);
    let w = wires(0, n);
    let v = fields(&w[3..]);
    let m = b.advice(3);
    b.right.push(port(
        COUNTS,
        &[
            &[w[0].clone(), w[1].clone(), m[0].clone(), w[2].clone()],
            &m[1..],
        ],
    ));
    let count = b.bits(&m[0], Y + 1);
    let live = keccak::prefix(&mut b, &count, &v[..Y]);
    let z = Y + l.slots;
    let i = b.bits(&w[1], l.z);
    let zz = b.eq(&v[z..z + l.z], &i);
    let zp = b.eq(&v[z + l.z..], &i);
    let core = b.mul(zz, live.clone());
    let mut values = vec![];
    for s in &m[1..] {
        let sb = b.bits(s, l.slots + 1);
        let active = keccak::prefix(&mut b, &sb, &v[Y..z]);
        values.push(b.mul(active, core.clone()));
    }
    values.push(b.mul(zp, live));
    let result = packed(&mut b, &values);
    b.finish(Some(SUPPORT), result)
}
struct Shared {
    cur: Cursor,
    v: Vec<Expr>,
}
impl Shared {
    /// Advance the native, Boolean and product checks together, with no
    /// Keccak message. Instance and component coordinates use this schedule.
    fn common_round(&mut self, b: &mut Builder) -> Expr {
        let on = Expr::lit(ONE);
        let off = Expr::default();
        self.round(
            b,
            [on.clone(), on.clone(), on.clone(), off.clone(), off, on],
        )
        .1
    }

    fn round(&mut self, b: &mut Builder, flags: [Expr; 6]) -> (Vec<Expr>, Expr) {
        let mut a = vec![self.cur.child.clone(), self.cur.at.clone()];
        a.extend(flags.map(|v| b.base(v)));
        a.extend(packed(b, &self.v));
        let out = b.call(C(AXIS as u64), a, 15);
        self.cur.at = out[0].clone();
        let p = fields(&out[1..]);
        self.v = p[..3].to_vec();
        (p[3..6].to_vec(), p[6].clone())
    }
}
#[test]
fn gate_accepts_fewer_native_rows_than_keccak_rounds() {
    // A four-group XMSS split fits ten row coordinates. Building the
    // equality checks asserts that the two evaluation points agree in length.
    let _ = gate(Layout {
        components: 11,
        a: 10,
        x: 14,
        z: 4,
        slots: 4,
        word_bits: 6,
        gamma: 52,
    });
}

fn gate(l: Layout) -> Definition {
    let pack = rs64::MESSAGE;
    let max = Y + l.z + l.slots - 1;
    let n = 4 + 1 + 2 * max + 4;
    let mut b = Builder::new(n, 1);
    let w = wires(0, n);
    let id = &w[0];
    let yy = table(&mut b, &w[2], 5);
    let nb = b.bits(&w[3], Y + 1);
    let keccak_live = b.above_powers_of_two(&nb);
    let dim = b.base(encode(&yy, |i| (i + l.z + l.slots - 1) as u64));
    b.right
        .push(port(common::TREE, &[&[id.clone(), C(0), dim], &w[4..]]));
    b.right.push(port(common::NEXT, &[&w[..4], &[C(0)]]));
    let par = fields(&w[5..5 + 2 * max]);
    let roots = fields(&w[5 + 2 * max..]);
    let tau = parameter(&mut b, id, 0, l.a + Y + l.z);
    let q = parameter(&mut b, id, 1, l.a + Y + l.z);
    let mu = parameter(&mut b, id, 2, pack + 1);
    let gamma = parameter(&mut b, id, 3, l.gamma);
    let beta = parameter(&mut b, id, 4, 1).pop().unwrap();
    let mut cur = Cursor {
        child: id.clone(),
        at: w[4].clone(),
    };
    let mix = cur.sample(&mut b, 0);
    let pc = b.mul(mix.clone(), roots[1].clone()).add(&roots[0]);
    let mut shared = Shared {
        cur,
        v: vec![Expr::default(), mu[pack].clone(), pc],
    };
    let one = Expr::lit(ONE);
    let zero = Expr::default();
    // The first four instance coordinates precede the first Keccak pack.
    // RS64 acts on gate rows, so all three common claims participate here.
    let mut high = Vec::with_capacity(Y);
    for _ in 0..BEFORE_KECCAK {
        high.push(shared.common_round(&mut b));
    }
    let mut tape = (0..PRODUCT_BITS)
        .map(|_| shared.cur.read(&mut b))
        .collect::<Vec<_>>();
    tape.push(
        shared
            .cur
            .sample(&mut b, grinding_bits((PRODUCT_BITS - 1) as u128)),
    );
    let (m, r) = shared.round(
        &mut b,
        [
            zero.clone(),
            zero.clone(),
            zero.clone(),
            one.clone(),
            zero.clone(),
            one.clone(),
        ],
    );
    tape.extend([m[0].clone(), m[1].clone(), r]);
    let mut rows = vec![];
    for j in BEFORE_KECCAK..Y {
        let chi = keccak_live[j].clone();
        let on = sum(&yy[j + 1..]);
        let (m, r) = shared.round(
            &mut b,
            [
                on.clone(),
                on.clone(),
                on.clone(),
                chi.clone(),
                zero.clone(),
                on,
            ],
        );
        // A coordinate used only by the common layer carries no Keccak challenge.
        let kr = b.mul(chi, r.clone());
        tape.extend([m[0].clone(), m[1].clone(), kr]);
        high.push(r);
    }
    let z = (0..l.z)
        .map(|_| shared.common_round(&mut b))
        .collect::<Vec<_>>();
    let active = |j: usize| {
        Expr::lit(if j < l.slots - 1 {
            ONE
        } else {
            crate::transcript::ZERO
        })
    };
    let boolean_row = |j: usize| {
        if j < l.a - rs64::LOW {
            one.clone()
        } else {
            zero.clone()
        }
    };
    // Keccak always draws 11 local challenges. A smaller program finishes
    // its native gate rows earlier and only uses the prefix of those draws.
    for j in 0..11 {
        let (m, r) = shared.round(
            &mut b,
            [
                if j < l.a { one.clone() } else { zero.clone() },
                boolean_row(j),
                active(j),
                zero.clone(),
                one.clone(),
                one.clone(),
            ],
        );
        tape.extend(m);
        tape.push(r.clone());
        if j < l.a {
            rows.push(r);
        }
    }
    tape.extend((0..3).map(|_| shared.cur.read(&mut b)));
    tape.push(shared.cur.sample(&mut b, 0));
    let raw = packed(&mut b, &tape);
    keccak::tape(&mut b, id, &C(11), &raw, true);
    let mut endpoint = vec![];
    for j in 0..15 {
        let on = if j < 4 {
            keccak_live[j].clone()
        } else {
            one.clone()
        };
        endpoint.extend([
            shared.cur.io(&mut b, on.clone(), true, C(0)),
            shared.cur.io(&mut b, on.clone(), true, C(0)),
            shared.cur.io(&mut b, on, false, C(0)),
        ]);
    }
    endpoint.push(shared.cur.read(&mut b));
    let raw = packed(&mut b, &endpoint);
    keccak::tape(&mut b, id, &C(12), &raw, true);
    for j in 11..l.a {
        rows.push(
            shared
                .round(
                    &mut b,
                    [
                        one.clone(),
                        boolean_row(j),
                        active(j),
                        zero.clone(),
                        zero.clone(),
                        one.clone(),
                    ],
                )
                .1,
        );
    }
    // The first seven instance weights are fixed. Missing coordinates
    // are zero, which restricts the weights to the shorter live prefix.
    let fixed = rs64::INNER;
    let bit_rows = &rows[..l.a - rs64::LOW];
    let p = [bit_rows, &high[fixed..], &z[..]].concat();
    let qh = [&q[rs64::LOW..l.a], &q[l.a + fixed..]].concat();
    let mut beq = b.eq(&p, &qh);
    {
        // inner[i + 8*j] = u^i y^j, so the multilinear extension
        // factors into one affine term for each bit of the index.
        let weights = rs64::inner();
        let weight = b.product(
            high[..fixed]
                .iter()
                .enumerate()
                .map(|(i, x)| x.clone().scale(ONE + weights[1 << i]).plus_one()),
        );
        beq = b.mul(beq, weight);
    }
    let abc = (0..3).map(|_| shared.cur.read(&mut b)).collect::<Vec<_>>();
    let ab = b.mul(abc[0].clone(), abc[1].clone());
    let c = abc[2].clone().add(&ab);
    let terminal = b.mul(beq, c);
    b.zero(terminal.add(&shared.v[1]));
    let bit_scale = (0..3)
        .map(|_| shared.cur.sample(&mut b, 0))
        .collect::<Vec<_>>();
    shared.v[1] = b.dot(&bit_scale, &abc);
    let mut low = vec![];
    for _ in 0..rs64::LOW {
        let (next, r) = poly2(&mut b, &mut shared.cur, shared.v[1].clone(), one.clone());
        shared.v[1] = next;
        low.push(r);
    }
    let merged = shared.cur.read(&mut b);
    let lo = b.eq_table(&low);
    let muv = b.dot(&mu[..pack], &lo);
    let term = b.mul(muv, merged.clone());
    b.zero(term.add(&shared.v[1]));
    let boolean_point = [&low[..], bit_rows].concat();
    let y = high;
    let abc = (0..3).map(|_| shared.cur.read(&mut b)).collect::<Vec<_>>();
    let n_eq = b.eq(&tau, &[rows.clone(), y.clone(), z.clone()].concat());
    let cv = b.mul(abc[0].clone(), abc[1].clone()).add(&abc[2]);
    let term = b.mul(n_eq, cv);
    b.zero(term.add(&shared.v[0]));
    let left = [shared.cur.read(&mut b), shared.cur.read(&mut b)];
    let right = [shared.cur.read(&mut b), shared.cur.read(&mut b)];
    let mut terms = vec![];
    for i in 0..Y {
        let old = b.mul(sum(&yy[i + 1..]), par[i].clone());
        terms.push(y[i].clone().plus_one().add(&old));
    }
    for (j, x) in z.iter().chain(&rows[..l.slots - 1]).enumerate() {
        let old = b.dot(&yy[..=Y], &par[j..=Y + j]);
        terms.push(x.clone().plus_one().add(&old));
    }
    let eq = b.product(terms);
    let p = b.mul(left[0].clone(), left[1].clone());
    let f = b.product([mix, right[0].clone(), right[1].clone()]).add(&p);
    let t = b.mul(eq, f);
    b.zero(t.add(&shared.v[2]));
    let child = shared.cur.sample(&mut b, 0);
    let slot = [vec![child.clone()], rows[..l.slots - 1].to_vec()].concat();
    let lr = [left, right].map(|p| b.mul(child.clone(), p[0].clone().add(&p[1])).add(&p[0]));
    let mut scales = (0..3)
        .map(|_| shared.cur.sample(&mut b, 0))
        .collect::<Vec<_>>();
    let mut val = b.dot(&scales, &abc);
    let alpha = shared.cur.sample(&mut b, 0);
    val = val.add(&b.mul(alpha.clone(), merged));
    scales.extend(bit_scale.into_iter().map(|s| b.mul(alpha.clone(), s)));
    let guessed = fields(&b.advice(4));
    for i in 0..2 {
        let scale = shared.cur.sample(&mut b, 0);
        let term = b
            .mul(beta.clone().plus_one(), guessed[i].clone())
            .add(&lr[i])
            .plus_one();
        val = val.add(&b.mul(scale.clone(), term));
        scales.push(scale);
    }
    let mut point = vec![];
    for _ in 0..1 + l.x + l.z {
        let (next, r) = poly2(&mut b, &mut shared.cur, val, one.clone());
        val = next;
        point.push(r);
    }
    let m = shared.cur.read(&mut b);
    let witness = shared.cur.read(&mut b);
    let zp = &point[1 + l.x..];
    let u = &point[..1 + l.x];
    let arg = packed(
        &mut b,
        &[y.clone(), slot.clone(), z.clone(), zp.to_vec()].concat(),
    );
    let mut totals = vec![Expr::default(); 3];
    for i in 0..l.components {
        let ret = b.call(
            C(SUPPORT as u64),
            [vec![id.clone(), C(i as u64), w[2].clone()], arg.clone()].concat(),
            6,
        );
        for (s, v) in totals.iter_mut().zip(fields(&ret)) {
            *s = s.clone().add(&v);
        }
    }
    for i in 0..2 {
        b.zero(guessed[i].clone().add(&totals[i]));
    }
    let rhs = b.product(
        [u[0].clone(), totals[2].clone()]
            .into_iter()
            .chain(u[1..].iter().cloned().map(Expr::plus_one)),
    );
    let rhs = b.mul(u[0].clone().plus_one(), witness.clone()).add(&rhs);
    let rhs = b.mul(m.clone(), rhs);
    b.zero(val.add(&rhs));
    let fields = [
        rows,
        boolean_point,
        slot,
        gamma,
        scales,
        u.to_vec(),
        z,
        zp.to_vec(),
        vec![m],
    ]
    .concat();
    let len = fields.len();
    let raw = packed(&mut b, &fields);
    let digest = b.hash(&[vec![C(FOLD_RECORD), C(1), C(len as u64)], raw].concat());
    b.left
        .push(port(fold::RECORD, &[&[id.clone(), C(1)], &digest]));
    publish(
        &mut b,
        id,
        5,
        &[u[1..].to_vec(), y, zp.to_vec(), vec![witness]].concat(),
        true,
    );
    b.left
        .push(port(CLOSE, &[&w[..4], &[shared.cur.at.clone()]]));
    b.finish(None, vec![shared.cur.at])
}
pub(super) struct Gate {
    #[cfg(feature = "prover")]
    plans: [Kernel; 4],
    #[cfg(feature = "prover")]
    l: Layout,
}
impl Gate {
    pub fn build(p: &mut Assembly, l: Layout) -> Self {
        assert_eq!(p.len(), ROOT);

        let root = p.add("gate.root", gate(l));
        let axis = p.add("gate.axis", axis());
        let support = p.add("gate.support", support(l));
        let coord = p.add("gate.coordinate", coordinate());
        #[cfg(not(feature = "prover"))]
        let _ = (root, axis, support, coord);
        Self {
            #[cfg(feature = "prover")]
            plans: [root, axis, support, coord],
            #[cfg(feature = "prover")]
            l,
        }
    }
    #[cfg(feature = "prover")]
    pub fn coordinate(
        &self,
        out: &mut [Vec<Vec<u64>>],
        inputs: &[u64],
        t: &mut super::transcript::Tape,
    ) -> crate::Result<Vec<u64>> {
        let (f, v) = self.plans[COORD - ROOT].run_io(inputs, &[], |r| match r {
            super::field::Request::Event {
                current,
                observe,
                bits,
            } => t.event(current, observe, bits),
            _ => unreachable!(),
        })?;
        f.emit(COORD, out);
        Ok(v)
    }
    #[cfg(feature = "prover")]
    pub fn frames(
        &self,
        out: &mut [Vec<Vec<u64>>],
        child: &super::prove::ChildWitness,
        tree: &[u64],
        params: &[Vec<u64>; 5],
        t: &mut super::transcript::Tape,
    ) -> crate::Result<Vec<u64>> {
        use super::field::Request;
        use crate::E;
        use crate::transcript::{ZERO, eq_index, prefix_weight};
        let (id, node, trace, claim) = (child.ordinal, child.node, child.trace, child.claims);
        let meta = &child.app.verifier.program().components;
        let l = self.l;
        let h = &node.header;
        let k = node.statement.counts[crate::programs::ranges::PERM];
        let args = [
            vec![
                id as u64,
                h.word_bits.into(),
                h.instance_bits.into(),
                k.into(),
            ],
            tree.to_vec(),
        ]
        .concat();
        let records = claim.records();
        let tensor = &records[1].1;
        let slot = &tensor[2 * l.a..2 * l.a + l.slots];
        let z = &tensor[tensor.len() - 2 * l.z - 1..tensor.len() - l.z - 1];
        let y = &trace.tiling[0].axes[1];
        let active: [E; 2] = std::array::from_fn(|s| {
            meta.iter()
                .zip(&node.statement.counts)
                .enumerate()
                .fold(ZERO, |v, (i, (c, &n))| {
                    v + eq_index(z, i)
                        * prefix_weight(y, n as usize)
                        * prefix_weight(slot, c.slots[s] as usize)
                })
        });
        let mut advice = params.concat();
        advice.extend(active.iter().flat_map(|a| [a.c0, a.c1]));
        let (frame, _) = self.plans[0].run_io(&args, &advice, |r| match r {
            Request::Event {
                current,
                observe,
                bits,
            } => t.event(current, observe, bits),
            Request::Call(COORD, w) => self.coordinate(out, w, t),
            Request::Call(c, w) if c == AXIS => {
                let (f, v) = self.plans[1].run_io(w, &[], |e| match e {
                    Request::Event {
                        current,
                        observe,
                        bits,
                    } => t.event(current, observe, bits),
                    _ => unreachable!(),
                })?;
                f.emit(AXIS, out);
                Ok(v)
            }
            Request::Call(c, w) if c == SUPPORT => {
                let i = w[1] as usize;
                let lr = meta[i].slots;
                let (f, v) = self.plans[2].run(
                    w,
                    &[node.statement.counts[i].into(), lr[0].into(), lr[1].into()],
                    |_, _| unreachable!(),
                )?;
                f.emit(SUPPORT, out);
                Ok(v)
            }
            Request::Call(c, w) => super::permutation_frame(out, c, w),
        })?;
        let logical = self.plans[0]
            .receipts(common::PARAMETERS, &frame)
            .into_iter()
            .flat_map(|v| v[3..].to_vec())
            .collect();
        frame.emit(ROOT, out);
        Ok(logical)
    }
}
