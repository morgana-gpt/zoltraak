use super::*;

mod columns;
use columns::Term;

pub(super) fn universal(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    stack: &[F64],
    ops: &tensor::Operands,
    y: &[F128],
    z0: &[F128],
) -> LocalPoint {
    let eqy = eq_table(y);
    let eqz = eq_table(z0);
    let maps = tables::InstanceProjection::new(y);
    let mut terms: Vec<_> = parts
        .iter()
        .map(|p| Term::new(p.projections(&maps, stack)))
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
    // Matrix support is sorted by (component, column, affine selector).
    // Each component can scatter its own live columns independently.
    let shift = 1 + s.x();
    let mask = (1u128 << shift) - 1;
    parallel::chunks_mut(&mut terms, 1, |c, term| {
        let start = sources.partition_point(|&i| i >> shift < c as u128);
        let end = sources.partition_point(|&i| i >> shift <= c as u128);
        term[0].prepare(
            sources[start..end]
                .iter()
                .zip(&products[start..end])
                .map(|(&i, &value)| ((i & mask) as usize, value)),
            eqz[c],
            eqy[..parts[c].n].iter().sum(),
        );
    });
    drop(products);
    let (a, mut m, mut f) = columns::prove(ps, &mut terms, s.x());
    m.resize(1 << s.z(), F128::ZERO);
    f.resize(m.len(), F128::ZERO);
    let (z, m, _) = poly::product(ps, m, f);
    ps.add_scalar(m);
    // The column folds retain W(a,y,c), before mixing in the constant.
    // Only the component coordinate remains for the logical witness opening.
    let ez = eq_table(&z);
    ps.add_scalar(terms.iter().zip(ez).map(|(t, w)| w * t.witness()).sum());
    LocalPoint {
        a: scalars(&a),
        y: scalars(y),
        z: scalars(&z),
    }
}
