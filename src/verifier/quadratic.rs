//! Batched final product layer and native/Boolean sumchecks. In each shared
//! coordinate every active polynomial is fixed before a challenge is drawn.
use super::{shape::Shape, tensor::Operands, tiling::LocalPoint};
use crate::{
    E, Result,
    error::require,
    transcript::{
        ONE, ProofTranscript, ZERO, dot, eq_eval, grinding_bits, multilinear_eval, poly_eval,
    },
    verifier::{product, rs64},
};

pub(super) fn fingerprint_degree(s: &Shape) -> u128 {
    let public = [s.statement.left.len(), s.statement.right.len()];
    (0..2)
        .map(|i| {
            s.program
                .components
                .iter()
                .zip(&s.statement.counts)
                .fold(public[i] as u128, |a, (c, &n)| {
                    a + u128::from(c.slots[i]) * u128::from(n)
                })
        })
        .max()
        .unwrap()
}
/// The two children of the final product gate vary along a private slot bit.
struct Frontier {
    point: Vec<E>,
    beta: E,
    gamma: Vec<E>,
    mix: E,
    value: E,
}
fn frontier(t: &mut ProofTranscript, s: &Shape) -> Result<Frontier> {
    t.grind_check(grinding_bits(fingerprint_degree(s)))?;
    let gamma = t.samples(s.program.tuple_words as usize);
    let beta = t.sample();
    let roots = [t.next_scalar()?, t.next_scalar()?];
    let external = product::boundary_products(s.statement, &gamma, beta);
    require(
        roots[0] * external[0] == roots[1] * external[1],
        "tiled permutation boundary",
    )?;
    let parents = product::verify_tree(t, s.y() + s.z() + s.slot_bits.saturating_sub(1), roots)?;
    let mix = t.sample();
    Ok(Frontier {
        point: parents[0].point.clone(),
        gamma,
        beta,
        mix,
        value: parents[0].value + mix * parents[1].value,
    })
}
/// Instance, component, then row. The product tree can finish its
/// private slot coordinates before the two gate checks finish their rows.
pub(super) struct Schedule<F> {
    pub points: [Vec<F>; 3],
    widths: [usize; 3],
    gates: [usize; 2],
    slot: usize,
}
impl<F> Schedule<F> {
    pub fn new(s: &Shape) -> Self {
        let slot = s.slot_bits.saturating_sub(1);
        Self {
            points: std::array::from_fn(|_| Vec::new()),
            widths: [s.y(), s.z(), s.a().max(slot)],
            gates: [s.a(), s.a() - rs64::LOW],
            slot,
        }
    }
    pub fn axis(&self) -> usize {
        (0..3)
            .find(|&i| self.points[i].len() < self.widths[i])
            .unwrap_or(3)
    }
    pub fn active(&self) -> [bool; 3] {
        match self.axis() {
            0 | 1 => [true; 3],
            2 => {
                [self.gates[0], self.gates[1], self.slot].map(|width| self.points[2].len() < width)
            }
            _ => [false; 3],
        }
    }
    pub fn push(&mut self, r: F) {
        let axis = self.axis();
        if axis < 3 {
            self.points[axis].push(r);
        }
    }
}
fn polynomial(t: &mut ProofTranscript, claim: E, degree: usize) -> Result<Vec<E>> {
    let c = t.next_scalar()?;
    let tail = t.next_scalars(degree - 1)?;
    Ok([vec![c, claim + tail.iter().copied().sum::<E>()], tail].concat())
}
struct Common {
    schedule: Schedule<E>,
    claims: [E; 3],
}
impl Common {
    fn round(
        &mut self,
        t: &mut ProofTranscript,
        k: Option<(crate::verifier::keccak::LayerAxis, E, Option<E>)>,
    ) -> Result<(E, E)> {
        let active = self.schedule.active();
        let mut polys = [vec![], vec![], vec![]];
        for i in 0..3 {
            if active[i] {
                polys[i] = polynomial(t, self.claims[i], 3)?;
            }
        }
        let (r, value) = if let Some((axis, claim, eq)) = k {
            super::keccak::challenge(t, axis, claim, eq)?
        } else {
            t.grind_check(grinding_bits(3))?;
            (t.sample(), ZERO)
        };
        for i in 0..3 {
            if active[i] {
                self.claims[i] = poly_eval(&polys[i], r);
            }
        }
        self.schedule.push(r);
        Ok((r, value))
    }
    fn with_keccak(
        &mut self,
        t: &mut ProofTranscript,
        axis: crate::verifier::keccak::LayerAxis,
        claim: E,
        eq: Option<E>,
    ) -> Result<(E, E)> {
        use crate::verifier::keccak::LayerAxis;
        if matches!(axis, LayerAxis::Pack(0)) {
            return super::keccak::challenge(t, axis, claim, eq);
        }
        if matches!(axis, LayerAxis::Local) {
            while self.schedule.axis() < 2 {
                self.round(t, None)?;
            }
        }
        self.round(t, Some((axis, claim, eq)))
    }
}
fn abc(t: &mut ProofTranscript, c: E, eq: E) -> Result<[E; 3]> {
    let v = [t.next_scalar()?, t.next_scalar()?, t.next_scalar()?];
    require(c == eq * (v[0] * v[1] + v[2]), "tiled quadratic terminal")?;
    Ok(v)
}
pub(super) struct Reduction {
    pub operands: Operands,
    pub y: Vec<E>,
    pub z0: Vec<E>,
    pub value: E,
    pub endpoints: Option<[super::keccak::Opening; 2]>,
}
#[cfg_attr(
    feature = "profile-verifier",
    tracing::instrument(name = "Verify common quadratic layer", skip_all)
)]
pub(super) fn reduce(
    t: &mut ProofTranscript,
    s: &Shape,
    prefix: Option<super::keccak::Prefix>,
    projections: &mut super::round_matrix::Projections,
) -> Result<Reduction> {
    let tau = LocalPoint::from_rounds(super::query(t, s.a() + s.y() + s.z())?, s.a(), s.y());
    let q = LocalPoint::from_rounds(super::query(t, s.a() + s.y() + s.z())?, s.a(), s.y());
    let values = t.next_scalars(rs64::MESSAGE)?;
    t.grind_check(grinding_bits(rs64::PRODUCT_DEGREE))?;
    let zeta = t.sample();
    let bit_start = rs64::evaluate(&values, zeta);
    let mu = rs64::weights(zeta);
    let f = frontier(t, s)?;
    let mut common = Common {
        schedule: Schedule::new(s),
        claims: [ZERO, bit_start, f.value],
    };
    let endpoints = if let Some(k) = prefix {
        for _ in 0..s.y().min(4) {
            common.round(t, None)?;
        }
        Some(super::keccak::base(
            t,
            s,
            k,
            projections,
            |t, axis, v, eq| common.with_keccak(t, axis, v, eq),
        )?)
    } else {
        None
    };
    while common.schedule.axis() < 3 {
        common.round(t, None)?;
    }
    let [y, z, rows] = common.schedule.points;
    let an = &rows[..s.a()];
    let mut slot = rows[..s.slot_bits.saturating_sub(1)].to_vec();
    let [nvalue, bvalue, pvalue] = common.claims;
    // Packing removes the six low row coordinates from the Boolean cubic
    // only. Native gates, the bus, and the Keccak base share every instance bit.
    let m = rs64::INNER.min(y.len());
    let packs = multilinear_eval(&rs64::inner()[..1 << m], &y[..m])? * eq_eval(&q.y[m..], &y[m..]);
    let ab = &an[..s.a() - rs64::LOW];
    let b_eq = eq_eval(&q.a[rs64::LOW..], ab) * packs * eq_eval(&q.z, &z);
    let bit = abc(t, bvalue, b_eq)?;
    let bit_scale: [E; 3] = std::array::from_fn(|_| t.sample());
    let (mut boolean, pending) =
        leanvm_verifier::transcript::sumcheck(t, dot(&bit_scale, &bit), 3, &[None; rs64::LOW])?;
    let merged = t.next_scalar()?;
    require(
        pending == multilinear_eval(&mu, &boolean)? * merged,
        "RS64 Boolean row normalization",
    )?;
    boolean.extend_from_slice(ab);
    let native = abc(
        t,
        nvalue,
        eq_eval(&tau.a, an) * eq_eval(&tau.y, &y) * eq_eval(&tau.z, &z),
    )?;
    let left = [t.next_scalar()?, t.next_scalar()?];
    let right = [t.next_scalar()?, t.next_scalar()?];
    let parent = [&y[..], &z, &slot].concat();
    require(
        pvalue == eq_eval(&parent, &f.point) * (left[0] * left[1] + f.mix * right[0] * right[1]),
        "tiled permutation frontier",
    )?;
    let child = t.sample();
    slot.insert(0, child);
    let lr = [left, right].map(|c| c[0] + child * (c[0] + c[1]));
    let mut scales = [ZERO; 8];
    for w in &mut scales[..3] {
        *w = t.sample();
    }
    let mut value = dot(&scales[..3], &native);
    let alpha = t.sample();
    value += alpha * merged;
    for (s, w) in scales[3..6].iter_mut().zip(bit_scale) {
        *s = alpha * w;
    }
    for i in 0..2 {
        scales[6 + i] = t.sample();
        value += scales[6 + i] * (lr[i] + ONE + (ONE + f.beta) * s.active_slots(&slot, &y, &z, i));
    }
    Ok(Reduction {
        operands: Operands {
            native: an.to_vec(),
            boolean,
            slot,
            gamma: f.gamma,
            scales,
        },
        y,
        z0: z,
        value,
        endpoints,
    })
}
