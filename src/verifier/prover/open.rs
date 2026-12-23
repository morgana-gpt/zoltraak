use super::*;

pub(super) fn universal(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    ops: &tensor::Operands,
    y: &[F128],
    z0: &[F128],
) -> LocalPoint {
    let eqy = eq_table(y);
    let eqz = eq_table(z0);
    let maps = tables::InstanceProjection::new(y);
    let columns: Vec<_> = parts
        .iter()
        .map(|p| p.projections(&eqy, &maps, p.input.len()))
        .collect();
    let [an, ab, slot] = [&ops.native, &ops.boolean, &ops.slot].map(|v| eq_table(&native_point(v)));
    let stride = 1 << s.program.words();
    let gamma = native_point(&ops.gamma);
    // The ordinary opening has independent word weights and a separate
    // component scale, but the same transpose as the folding prover.
    let matrix = s.key.matrix();
    let (support, sources) = matrix.support();
    let rows: Vec<_> = support
        .iter()
        .map(|&index| {
            let op = (index & 7) as usize;
            let row = (index >> 3) as usize;
            let weight = match op {
                0..=2 => an[row],
                3..=5 => ab[row],
                _ => slot[row / stride] * gamma[row % stride],
            };
            native(ops.scales[op]) * weight
        })
        .collect();
    let products = matrix.backward(&rows);
    let mut matrices = vec![Vec::new(); parts.len()];
    let width = 1 + s.x();
    let mask = (1u128 << width) - 1;
    for (&source, value) in sources.iter().zip(products) {
        let c = (source >> width) as usize;
        let j = (source & mask) as usize;
        matrices[c].resize(j + 1, F128::ZERO);
        matrices[c][j] = value * eqz[c];
    }
    let mut pairs = matrices
        .into_iter()
        .zip(&columns)
        .zip(parts)
        .map(|((mut m, col), p)| {
            let mut f = vec![F128::ZERO; (col.len() * 2).max(2)];
            for (dst, &x) in f.iter_mut().step_by(2).zip(col) {
                *dst = x;
            }
            f[1] = eqy[..p.n].iter().sum();
            let n = m.len().max(f.len());
            m.resize(n, F128::ZERO);
            f.resize(n, F128::ZERO);
            (m, f)
        })
        .collect::<Vec<_>>();
    let mut u = vec![];
    for _ in 0..1 + s.x() {
        let mut msg = [F128::ZERO; 3];
        for (m, f) in &mut pairs {
            if m.len() % 2 != 0 {
                m.push(F128::ZERO);
                f.push(F128::ZERO);
            }
            let v = crate::kernels::sumcheck::product_round(m, f);
            msg[0] += v[0];
            msg[2] += v[2];
        }
        ps.add_round_poly(&msg, false);
        let r = ps.sample();
        u.push(r);
        for (m, f) in &mut pairs {
            for v in [m, f] {
                let n = v.len().div_ceil(2);
                let mut dst = vec![F128::ZERO; n];
                crate::kernels::sumcheck::fold_adjacent(&mut dst, v, r);
                *v = dst;
            }
        }
    }
    let (mut m, mut f): (Vec<_>, Vec<_>) = pairs.iter().map(|(m, f)| (m[0], f[0])).unzip();
    m.resize(1 << s.z(), F128::ZERO);
    f.resize(m.len(), F128::ZERO);
    let (z, m, _) = poly::product(ps, m, f);
    ps.add_scalar(m);
    let ex = eq_table(&u[1..]);
    let ez = eq_table(&z);
    ps.add_scalar(
        columns
            .iter()
            .zip(ez)
            .map(|(col, w)| w * poly::dot(&ex[..col.len()], col))
            .sum(),
    );
    LocalPoint {
        a: scalars(&u[1..]),
        y: scalars(y),
        z: scalars(&z),
    }
}
