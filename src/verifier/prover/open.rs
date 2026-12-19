use super::*;

#[cfg(test)]
#[path = "open_bench.rs"]
mod benchmarks;

pub(super) fn universal(
    ps: &mut ProverState,
    s: &Shape,
    parts: &[Part],
    ops: &tensor::Operands,
    y: &[F128],
    z0: &[F128],
) -> LocalPoint {
    let projection_span = tracing::info_span!("Contraction active projections").entered();
    let eqy = eq_table(y);
    let eqz = eq_table(z0);
    let maps = tables::InstanceProjection::new(y);
    let columns: Vec<_> = parts
        .iter()
        .map(|p| if p.n == 0 { vec![] } else { p.projections(&eqy, &maps, p.input.len()) })
        .collect();
    drop(projection_span);
    let row_span = tracing::info_span!("Contraction row weights").entered();
    let [an, ab, slot] = [&ops.native, &ops.boolean, &ops.slot].map(|v| eq_table(&native_point(v)));
    let stride = 1 << s.program.words();
    let mut tuple = vec![F128::ZERO; (1 << s.slot_bits) * stride];
    for (row, &weight) in tuple.chunks_exact_mut(stride).zip(&slot) {
        for (v, &g) in row.iter_mut().zip(&ops.gamma) {
            *v = native(g) * weight;
        }
    }
    let rows: [Vec<_>; 8] = std::array::from_fn(|ch| {
        let weights = match ch {
            0..=2 => &an,
            3..=5 => &ab,
            _ => &tuple,
        };
        let scale = native(ops.scales[ch]);
        weights.iter().map(|&v| v * scale).collect()
    });
    drop(row_span);
    let range_span = tracing::info_span!("Contraction support ranges").entered();
    let support = s.key.prover_support();
    drop(range_span);
    let matrix_span = tracing::info_span!("Contraction active matrices").entered();
    let matrices = parallel::map_collect(parts.len(), |c| {
        if parts[c].n == 0 {
            return vec![];
        }
        let mut m = vec![];
        for e in support.component(c) {
            let weight = rows[e.channel as usize][e.row as usize];
            let j = e.column.map_or(1, |x| 2 * x as usize);
            if m.len() <= j {
                m.resize(j + 1, F128::ZERO);
            }
            m[j] += match e.coefficient {
                [1, 0] => weight,
                [a, 0] => weight.mul_base(F64(a)),
                _ => weight * native(e.value()),
            };
        }
        for value in &mut m {
            *value *= eqz[c];
        }
        m
    });
    drop(matrix_span);
    let fold_span = tracing::info_span!("Contraction source folds").entered();
    let mut pairs = matrices
        .into_iter()
        .zip(&columns)
        .zip(parts)
        .map(|((mut m, col), p)| {
            if p.n == 0 {
                // The projected source, including its affine coordinate,
                // is identically zero when the authenticated count is zero.
                return None;
            }
            let mut f = vec![F128::ZERO; (col.len() * 2).max(2)];
            for (dst, &x) in f.iter_mut().step_by(2).zip(col) {
                *dst = x;
            }
            f[1] = eqy[..p.n].iter().sum();
            let n = m.len().max(f.len());
            m.resize(n, F128::ZERO);
            f.resize(n, F128::ZERO);
            Some((m, f))
        })
        .collect::<Vec<_>>();
    let mut u = vec![];
    // Bound each indivisible task while sharing both dispatches across all
    // active components. The even, SIMD-aligned input width keeps every
    // adjacent pair wholly inside one job, including each component's tail.
    const SOURCE_CHUNK: usize = 4096;
    for _ in 0..1 + s.x() {
        for (m, f) in pairs.iter_mut().flatten() {
            if m.len() % 2 != 0 {
                m.push(F128::ZERO);
                f.push(F128::ZERO);
            }
        }
        let messages = {
            let jobs = pairs
                .iter()
                .flatten()
                .flat_map(|(m, f)| m.chunks(SOURCE_CHUNK).zip(f.chunks(SOURCE_CHUNK)))
                .collect::<Vec<_>>();
            // These kernel entrypoints are sequential (unlike the donor's
            // parallel sumcheck wrappers), so no pool dispatch is nested.
            parallel::map_collect(jobs.len(), |i| {
                let (m, f) = jobs[i];
                crate::kernels::sumcheck::product_round(m, f)
            })
        };
        let mut msg = [F128::ZERO; 3];
        // Collect in component/chunk order. F128 addition is exact, so reducing
        // the same adjacent-pair products per chunk preserves both coefficients.
        for v in messages {
            msg[0] += v[0];
            msg[2] += v[2];
        }
        ps.add_round_poly(&msg, false);
        let r = ps.sample();
        u.push(r);
        let mut folded = pairs
            .iter()
            .map(|pair| {
                pair.as_ref()
                    .map(|(m, f)| (vec![F128::ZERO; m.len() / 2], vec![F128::ZERO; f.len() / 2]))
            })
            .collect::<Vec<_>>();
        {
            let mut jobs: Vec<(&[F128], &mut [F128])> = vec![];
            for (source, destination) in pairs.iter().zip(&mut folded) {
                if let (Some((m, f)), Some((dm, df))) = (source, destination) {
                    for (src, dst) in [
                        (m.as_slice(), dm.as_mut_slice()),
                        (f.as_slice(), df.as_mut_slice()),
                    ] {
                        jobs.extend(
                            src.chunks(SOURCE_CHUNK)
                                .zip(dst.chunks_mut(SOURCE_CHUNK / 2)),
                        );
                    }
                }
            }
            // Safe slice partitioning makes every destination disjoint. Each
            // source has already received exactly the old odd-length zero pad.
            parallel::chunks_mut(&mut jobs, 1, |_, job| {
                let (source, destination) = &mut job[0];
                crate::kernels::sumcheck::fold_adjacent(destination, source, r);
            });
        }
        // Keep source borrows alive until the global fold finishes, then move
        // the new vectors without changing component order or inactive entries.
        pairs = folded;
    }
    drop(fold_span);
    let (mut m, mut f): (Vec<_>, Vec<_>) = pairs.iter().map(|pair| {
        pair.as_ref().map_or((F128::ZERO, F128::ZERO), |(m, f)| (m[0], f[0]))
    }).unzip();
    let inactive: Vec<_> = parts.iter().map(|part| part.n == 0).collect();
    if inactive.iter().any(|&selected| selected) {
        let _inactive_span = tracing::info_span!("Contraction inactive matrices").entered();
        // Keep every matrix value for the component-axis product. Inactive
        // matrices can pair with active sources after interpolation off-cube.
        let values = s.key.program.matrices.source_contractions(
            s.program, ops, &scalars(&u), &inactive,
        ).unwrap_or_else(|error| {
            crate::error::must_not_happen(crate::ErrorPath::Proving, error)
        });
        for (component, value) in values.into_iter().enumerate() {
            if inactive[component] {
                m[component] = native(value) * eqz[component];
            }
        }
    }
    m.resize(1 << s.z(), F128::ZERO);
    f.resize(m.len(), F128::ZERO);
    let (z, m, _) = tracing::info_span!("Contraction component product")
        .in_scope(|| poly::product(ps, m, f));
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
