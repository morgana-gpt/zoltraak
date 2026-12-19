pub(crate) struct Operands<'a> {
    pub component: usize,
    pub row: usize,
    pub words: [&'a [u64]; 3],
}
impl Operands<'_> {
    fn packs(&self) -> usize {
        self.words.iter().map(|w| w.len()).max().unwrap()
    }
    #[inline]
    fn word(&self, j: usize, pack: usize) -> u64 {
        self.words[j].get(pack).copied().unwrap_or(0)
    }
}
pub(crate) fn fold(rows: &[Operands], mu: &[F128]) -> Vec<Vec<[F128; 3]>> {
    assert_eq!(mu.len(), 1 << LOW);
    let mut table = vec![F128::ZERO; 8 << 8];
    for k in 0..8 {
        for v in 1..256usize {
            let bit = v.trailing_zeros() as usize;
            table[k << 8 | v] = table[k << 8 | (v & (v - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| {
        (0..8).fold(F128::ZERO, |v, k| {
            v + table[k << 8 | (word >> (8 * k)) as usize & 255]
        })
    };
    parallel::map_collect(rows.len(), |i| {
        let row = &rows[i];
        (0..row.packs())
            .map(|p| std::array::from_fn(|j| at(row.word(j, p))))
            .collect()
    })
}
pub(crate) fn fold_blocked(rows: &[Operands], mu: &[F128], block: usize) -> Vec<Vec<[F128; 3]>> {
    assert_eq!(mu.len(), 1 << LOW);
    assert!(block > 0);
    // Keep row-local allocation and the established inner loop when rows can
    // already occupy every worker. Splitting balanced rows adds allocation and
    // dispatch overhead. A few heavy rows among many short rows still need
    // independent instance blocks to avoid one guided claim taking all work.
    let workers = parallel::num_threads().max(1);
    let total: u128 = rows.iter().map(|row| row.packs() as u128).sum();
    let largest = rows.iter().map(Operands::packs).max().unwrap_or(0) as u128;
    let average = total.div_ceil(rows.len().max(1) as u128);
    if workers == 1 || rows.len() >= workers && largest <= 4 * average {
        return fold(rows, mu);
    }
    let mut table = vec![F128::ZERO; 8 << 8];
    for k in 0..8 {
        for value in 1..256usize {
            let bit = value.trailing_zeros() as usize;
            table[k << 8 | value] = table[k << 8 | (value & (value - 1))] + mu[8 * k + bit];
        }
    }
    let at = |word: u64| {
        (0..8).fold(F128::ZERO, |sum, k| {
            sum + table[k << 8 | (word >> (8 * k)) as usize & 255]
        })
    };
    let mut out: Vec<Vec<[F128; 3]>> = rows.iter()
        .map(|row| Vec::with_capacity(row.packs())).collect();
    let jobs: Vec<_> = rows.iter().zip(&mut out).flat_map(|(row, destination)| {
        let pointer = parallel::SendPtr(destination.as_mut_ptr());
        (0..row.packs()).step_by(block).map(move |first| {
            (row, pointer, first, (row.packs() - first).min(block))
        })
    }).collect();
    parallel::for_each(jobs.len(), |i| {
        let (row, pointer, first, live) = jobs[i];
        for pack in first..first + live {
            let value = std::array::from_fn(|operand| at(row.word(operand, pack)));
            // SAFETY: the jobs partition every owned output row. Each slot is
            // initialized once and dispatch joins before any length is set.
            unsafe { pointer.add(pack).write(value) };
        }
    });
    for (destination, row) in out.iter_mut().zip(rows) {
        // SAFETY: all slots were initialized above. Worker panic unwinds
        // before this point, leaving the destination lengths at zero.
        unsafe { destination.set_len(row.packs()) };
    }
    out
}