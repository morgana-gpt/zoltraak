//! The root emits affine expressions directly over its physical witness. A
//! separate sequence of host instructions supplies advice, call outputs and
//! product values in dependency order. No word-addressed program is lowered.
pub(super) use crate::dsl::field::Expr;
use crate::{
    E,
    description::{Tuple, WordSource},
    dsl::build::{AffineUN, Builder as Affine, BuiltComponent},
    transcript::ONE,
};
use WordSource::{Constant as C, Witness as W};
#[path = "field/witness.rs"]
mod witness;
pub(super) use witness::*;

pub(super) struct Definition {
    component: BuiltComponent,
    id: Option<usize>,
    plan: witness::Plan,
}
pub(super) struct Builder {
    b: Affine<'static, ()>,
    args: usize,
    results: usize,
    // Logical words can be slices of a single field or a one-bit value.
    words: Vec<AffineUN>,
    steps: Vec<Step>,
    allocations: Vec<usize>,
    pub left: Vec<Tuple>,
    pub right: Vec<Tuple>,
}

#[cfg_attr(not(feature = "prover"), allow(dead_code))]
enum Step {
    Advice(usize),
    Event(WordSource, WordSource, bool, WordSource),
    Call(WordSource, Vec<WordSource>, usize),
    And(Expr, Expr),
    Mul(Expr, Expr),
    MulBase(Expr, Expr),
    Inverse(Expr),
    Field(Expr, bool),
    Slice(WordSource, usize, usize),
    Sum(WordSource, WordSource),
}

impl Builder {
    pub fn new(args: usize, results: usize) -> Self {
        Self::with_args(&wires(0, args), results)
    }

    /// Specializations keep the same logical argument indices as the caller.
    /// A literal is wired directly and occupies no private witness slot.
    pub fn with_args(args: &[WordSource], results: usize) -> Self {
        let mut this = Self {
            b: Affine::new(&(), &[]),
            args: args.len(),
            results,
            words: vec![],
            steps: vec![],
            allocations: vec![],
            left: vec![],
            right: vec![],
        };
        for (i, arg) in args.iter().enumerate() {
            match arg {
                W(j) if *j as usize == i => {
                    this.input(64);
                }
                C(_) => {
                    let x = this.wire(arg);
                    this.push(x);
                }
                _ => panic!("expected a positional argument or a literal"),
            }
        }
        this
    }
    pub fn scoped<R>(&mut self, name: &'static str, build: impl FnOnce(&mut Self) -> R) -> R {
        Affine::allocation_group_with(self, name, |b| &mut b.b, build)
    }
    fn push(&mut self, x: AffineUN) -> WordSource {
        let w = W(self.words.len().try_into().unwrap());
        self.words.push(x);
        w
    }
    fn input(&mut self, bits: usize) -> WordSource {
        self.allocations.push(self.words.len());
        let x = self.b.private_input(bits);
        self.push(x)
    }
    fn inputs(&mut self, n: usize) -> Vec<WordSource> {
        (0..n).map(|_| self.input(64)).collect()
    }
    fn wire(&mut self, w: &WordSource) -> AffineUN {
        match *w {
            C(v) => self.b.constant(64, &[v]),
            W(i) => self.words[i as usize],
            _ => unreachable!(),
        }
    }
    fn wide(&mut self, w: &WordSource) -> AffineUN {
        let x = self.wire(w);
        if x.bits() == 64 {
            x
        } else {
            self.b.wire_sum(64, vec![], [(x, 0, 0, x.bits())])
        }
    }
    fn expr(&mut self, v: &Expr) -> AffineUN {
        let mut parts = Vec::with_capacity(v.0.terms.len());
        for &(i, k) in &v.0.terms {
            let x = self.words[i as usize];
            match k {
                [1, 0] => parts.push((x, 0, 0, x.bits())),
                [0, 1] => parts.push((x, 0, 64, x.bits())),
                [lo, hi] => {
                    let x = self.b.wire_sum(128, vec![], [(x, 0, 0, x.bits())]);
                    let v = self.b.field_scale(x, E::new(lo, hi));
                    parts.push((v, 0, 0, 128));
                }
            }
        }
        self.b.wire_sum(128, v.0.constant.to_vec(), parts)
    }
    fn bit(&self, v: &Expr) -> bool {
        v.0.constant[0] < 2
            && v.0.constant[1] == 0
            && v.0
                .terms
                .iter()
                .all(|&(i, c)| c == [1, 0] && self.words[i as usize].bits() == 1)
    }
    fn halves(&mut self, x: AffineUN) -> Vec<WordSource> {
        [0, 64]
            .into_iter()
            .map(|offset| {
                let y = self.b.wire_sum(64, vec![], [(x, offset, 0, 64)]);
                self.push(y)
            })
            .collect()
    }
    pub fn advice(&mut self, n: usize) -> Vec<WordSource> {
        self.steps.push(Step::Advice(n));
        self.inputs(n)
    }
    pub fn event(
        &mut self,
        at: WordSource,
        on: WordSource,
        observe: bool,
        bits: WordSource,
    ) -> Vec<WordSource> {
        self.steps.push(Step::Event(at, on, observe, bits));
        self.inputs(3)
    }
    pub fn call(&mut self, id: WordSource, args: Vec<WordSource>, n: usize) -> Vec<WordSource> {
        self.steps.push(Step::Call(id.clone(), args.clone(), n));
        let out = self.inputs(n);
        self.left.push([vec![C(0), id], args, out.clone()].concat());
        out
    }
    /// The caller supplies a Boolean flag. Keep packed field expressions
    /// in the same representation as the rest of the recursive verifier.
    pub fn select(&mut self, flag: Expr, yes: Expr, no: Expr) -> Expr {
        let change = self.mul(flag, yes.add(&no));
        no.add(&change)
    }
    pub fn select_words(
        &mut self,
        flag: &Expr,
        yes: &[WordSource],
        no: &[WordSource],
    ) -> Vec<WordSource> {
        assert_eq!(yes.len(), no.len());
        let pairable = flag.is_base() && !flag.0.terms.is_empty();
        let mut out = Vec::with_capacity(yes.len());
        for (x, y) in yes.chunks(2).zip(no.chunks(2)) {
            // A base-field selector acts independently on the two limbs.
            // Keep literal differences affine and identical words free.
            if pairable
                && x.len() == 2
                && x.iter()
                    .zip(y)
                    .all(|(a, b)| a != b && !matches!((a, b), (C(_), C(_))))
            {
                let selected = self.select(flag.clone(), Expr::pair(x), Expr::pair(y));
                out.extend(self.field(selected));
            } else {
                for (a, b) in x.iter().zip(y) {
                    let selected = self.select(flag.clone(), Expr::word(a), Expr::word(b));
                    out.push(self.base(selected));
                }
            }
        }
        out
    }
    /// Switch a complete message to its idle tag and zero payload.
    pub fn masked_port(&mut self, on: &Expr, tag: u64, idle: u64, data: &[WordSource]) -> Tuple {
        if on.0.terms.is_empty() && on.0.constant == [1, 0] {
            return port(tag, &[data]);
        }
        let active = on.clone().scale(E::new(tag ^ idle, 0));
        let mut out = Vec::with_capacity(data.len() + 1);
        out.push(self.base(active.add(&Expr::lit(E::new(idle, 0)))));
        out.extend(self.select_words(on, data, &vec![C(0); data.len()]));
        out
    }
    fn bit_wire(&mut self, x: AffineUN) -> AffineUN {
        self.b.wire_sum(1, vec![], [(x, 0, 0, 1)])
    }
    pub fn mul(&mut self, a: Expr, c: Expr) -> Expr {
        if a.0.terms.is_empty() {
            return c.scale(E::new(a.0.constant[0], a.0.constant[1]));
        }
        if c.0.terms.is_empty() {
            return a.scale(E::new(c.0.constant[0], c.0.constant[1]));
        }
        let bits = self.bit(&a) && self.bit(&c);
        if !bits && a.is_base() && c.is_base() {
            return Expr::word(&self.base_product(a, c, 64));
        }
        let (x, y) = (self.expr(&a), self.expr(&c));
        self.allocations.push(self.words.len());
        if bits {
            self.steps.push(Step::And(a, c));
            let (x, y) = (self.bit_wire(x), self.bit_wire(y));
            let z = self.b.and(x, y);
            Expr::word(&self.push(z))
        } else {
            self.steps.push(Step::Mul(a, c));
            let z = self.b.field_mul(x, y);
            Expr::pair(&self.halves(z))
        }
    }
    /// The same field row binds all 128 bits. Literal zeros above the
    /// requested width enforce the bound without a second range check.
    pub fn base_product(&mut self, a: Expr, c: Expr, width: usize) -> WordSource {
        assert!(a.is_base() && c.is_base() && (1..=64).contains(&width));
        let (x, y) = (self.expr(&a), self.expr(&c));
        self.steps.push(Step::MulBase(a, c));
        let product = self.input(width);
        let wire = self.wire(&product);
        let result = self.b.wire_sum(128, vec![], [(wire, 0, 0, width)]);
        self.b.assert_field_mul(x, y, result);
        product
    }
    pub fn field(&mut self, a: Expr) -> Vec<WordSource> {
        match (a.0.constant, a.0.terms.as_slice()) {
            ([lo, hi], []) => return vec![C(lo), C(hi)],
            ([0, 0], [(i, [1, 0]), (j, [0, 1])]) => return vec![W(*i), W(*j)],
            _ => {}
        }
        let x = self.expr(&a);
        self.steps.push(Step::Field(a, true));
        self.halves(x)
    }
    pub fn base(&mut self, a: Expr) -> WordSource {
        match (a.0.constant, &a.0.terms[..]) {
            ([lo, 0], []) => return C(lo),
            ([0, 0], [(i, [1, 0])]) => return W(*i),
            _ => {}
        }
        let x = self.expr(&a);
        if !a.is_base() {
            self.zero_slice(x, 64, 64);
        }
        let n = if self.bit(&a) { 1 } else { 64 };
        let w = self.b.wire_sum(n, vec![], [(x, 0, 0, n)]);
        self.steps.push(Step::Field(a, false));
        self.push(w)
    }
    pub fn zero(&mut self, a: Expr) {
        if a.0.terms.is_empty() && a.0.constant == [0; 2] {
            return;
        }
        let w = self.expr(&a);
        if self.bit(&a) {
            self.zero_slice(w, 0, 1)
        } else {
            let zero = self.b.constant(128, &[0, 0]);
            let one = self.b.constant(128, &[1, 0]);
            self.b.assert_field_mul(w, one, zero);
        }
    }
    pub fn nonzero(&mut self, a: Expr) {
        let w = self.expr(&a);
        let one = self.b.constant(128, &[1, 0]);
        let inv = self.b.private_input(128);
        self.steps.push(Step::Inverse(a));
        self.allocations.push(self.words.len());
        self.halves(inv);
        self.b.assert_field_mul(w, inv, one);
    }
    pub fn zero_low(&mut self, w: &WordSource, n: usize) {
        let x = self.wide(w);
        self.zero_slice(x, 0, n);
    }
    fn zero_slice(&mut self, x: AffineUN, start: usize, n: usize) {
        if n == 0 {
            return;
        }
        let bits = self.b.wire_sum(n, vec![], [(x, start, 0, n)]);
        let zero = self.b.constant(n, &vec![0; n.div_ceil(64)]);
        self.b.assert_and(bits, bits, zero);
    }
    pub fn zero_product(&mut self, a: Expr, c: Expr) {
        self.assert_product(a, c, Expr::default());
    }
    /// When the result is already known, constrain it directly. This saves
    /// the product witness and the separate row comparing it to the result.
    pub fn assert_product(&mut self, a: Expr, c: Expr, z: Expr) {
        if a.0.terms.is_empty() || c.0.terms.is_empty() {
            let v = self.mul(a, c);
            self.zero(v.add(&z));
            return;
        }
        let (x, y, r) = (self.expr(&a), self.expr(&c), self.expr(&z));
        if self.bit(&a) && self.bit(&c) && self.bit(&z) {
            let (x, y, r) = (self.bit_wire(x), self.bit_wire(y), self.bit_wire(r));
            self.b.assert_and(x, y, r);
        } else {
            self.b.assert_field_mul(x, y, r);
        }
    }
    pub fn same(&mut self, x: &[WordSource], y: &[WordSource]) {
        assert_eq!(x.len(), y.len());
        let (x, tail_x) = x.as_chunks::<2>();
        let (y, tail_y) = y.as_chunks::<2>();
        for (a, b) in x.iter().zip(y) {
            self.zero(Expr::pair(a).add(&Expr::pair(b)));
        }
        if let ([a], [b]) = (tail_x, tail_y) {
            self.zero(Expr::word(a).add(&Expr::word(b)));
        }
    }
    pub fn unsigned(&mut self, w: &WordSource, n: usize) {
        if let C(value) = w {
            assert!(n >= 64 || value >> n == 0, "literal exceeds unsigned width");
            return;
        }
        let x = self.wire(w);
        if x.bits() > n {
            self.zero_slice(x, n, x.bits() - n);
        }
    }
    pub fn slice(&mut self, w: &WordSource, start: usize, n: usize) -> WordSource {
        assert!(n > 0 && start + n <= 64);
        if let C(v) = w {
            return C((v >> start) & (u64::MAX >> (64 - n)));
        }
        let x = self.wide(w);
        let y = self.b.wire_sum(n, vec![], [(x, start, 0, n)]);
        self.steps.push(Step::Slice(w.clone(), start, n));
        self.push(y)
    }
    /// Extract a little-endian window of a challenge, joining
    /// two slices only when the window straddles the limb boundary.
    pub fn window(&mut self, w: &[WordSource], start: usize, n: usize) -> Expr {
        assert!(n > 0 && n <= 64 && start + n <= w.len() * 64);
        let (i, offset) = (start / 64, start % 64);
        let lo = n.min(64 - offset);
        let low = Expr::word(&self.slice(&w[i], offset, lo));
        if lo == n {
            return low;
        }
        let high = Expr::word(&self.slice(&w[i + 1], 0, n - lo));
        low.add(&high.scale(E::new(1 << lo, 0)))
    }
    pub fn bits(&mut self, w: &WordSource, n: usize) -> Vec<Expr> {
        self.unsigned(w, n);
        (0..n).map(|i| Expr::word(&self.slice(w, i, 1))).collect()
    }
    pub fn check_sum(&mut self, a: &WordSource, c: &WordSource, s: &WordSource) {
        self.check_sum_width(a, c, s, 32)
    }
    fn check_sum_width(&mut self, a: &WordSource, c: &WordSource, s: &WordSource, n: usize) {
        for word in [a, c, s] {
            self.unsigned(word, n);
        }
        let (a, c, s) = (self.wide(a), self.wide(c), self.wide(s));
        // The carries into each bit are a XOR c XOR sum. Check their
        // recurrence in parallel, with zero initial and terminal carry.
        let carry = self
            .b
            .wire_sum(n, vec![], [(a, 0, 0, n), (c, 0, 0, n), (s, 0, 0, n)]);
        self.zero_slice(carry, 0, 1);
        let lhs = self.b.wire_sum(n, vec![], [(a, 0, 0, n), (carry, 0, 0, n)]);
        let rhs = self.b.wire_sum(n, vec![], [(c, 0, 0, n), (carry, 0, 0, n)]);
        let result = self
            .b
            .wire_sum(n, vec![], [(carry, 0, 0, n), (carry, 1, 0, n - 1)]);
        self.b.assert_and(lhs, rhs, result);
    }
    pub fn add32(&mut self, x: &WordSource, y: &WordSource) -> WordSource {
        self.add_width(x, y, 32)
    }
    pub fn add_width(&mut self, x: &WordSource, y: &WordSource, n: usize) -> WordSource {
        self.steps.push(Step::Sum(x.clone(), y.clone()));
        let s = self.input(n);
        self.check_sum_width(x, y, &s, n);
        s
    }
    // Used for packing bounded integers into a tuple key. Callers ensure
    // the shifted bits and the literal are disjoint and fit in one word.
    pub fn shifted(&mut self, x: &WordSource, shift: usize, tag: u64) -> WordSource {
        self.base(
            Expr::word(x)
                .scale(E::new(1 << shift, 0))
                .add(&Expr::lit(E::new(tag, 0))),
        )
    }
    pub fn increment(&mut self, x: &WordSource) -> WordSource {
        self.add32(x, &C(1))
    }
    pub fn finish(mut self, id: Option<usize>, outputs: Vec<WordSource>) -> Definition {
        assert_eq!(outputs.len(), self.results);
        if let Some(i) = id {
            self.right.push(
                [
                    vec![C(0), C(i as u64)],
                    wires(0, self.args),
                    outputs.clone(),
                ]
                .concat(),
            );
        }
        for t in std::mem::take(&mut self.right) {
            let xs: Vec<_> = t.iter().map(|x| self.wide(x)).collect();
            self.b.right(&xs);
        }
        let left = std::mem::take(&mut self.left);
        for t in &left {
            let xs: Vec<_> = t.iter().map(|x| self.wide(x)).collect();
            self.b.left(&xs);
        }
        let component = self.b.finish();
        let plan = witness::Plan::new(
            self.args,
            self.words.len(),
            self.steps,
            self.allocations,
            &component,
            left,
            outputs,
        );
        Definition {
            component,
            id,
            plan,
        }
    }
    pub fn permute(&mut self, input: Vec<WordSource>) -> Vec<WordSource> {
        assert_eq!(input.len(), 25);
        self.call(C(super::partition::PERM as u64), input, 25)
    }
    pub fn hash(&mut self, msg: &[WordSource]) -> Vec<WordSource> {
        // Keccak-256 on whole little-endian words. pad10*1 always uses a block.
        let mut state = vec![C(0); 25];
        let mut it = msg.chunks_exact(17);
        for block in &mut it {
            self.absorb(&mut state, block);
        }
        let tail = it.remainder();
        let mut block = vec![C(0); 17];
        block[..tail.len()].clone_from_slice(tail);
        block[tail.len()] = C(1);
        block[16] = C(if tail.len() == 16 { 1 } else { 0 } | 1 << 63);
        self.absorb(&mut state, &block);
        state[..4].to_vec()
    }
    fn absorb(&mut self, state: &mut Vec<WordSource>, block: &[WordSource]) {
        for (a, b) in state.iter_mut().zip(block) {
            *a = self.base(Expr::word(a).add(&Expr::word(b)));
        }
        *state = self.permute(std::mem::take(state));
    }
    pub fn product(&mut self, values: impl IntoIterator<Item = Expr>) -> Expr {
        values
            .into_iter()
            .fold(Expr::lit(ONE), |a, b| self.mul(a, b))
    }
    pub fn eq(&mut self, p: &[Expr], q: &[Expr]) -> Expr {
        assert_eq!(p.len(), q.len());
        self.product(p.iter().zip(q).map(|(a, b)| a.clone().plus_one().add(b)))
    }
    /// Split high bits first so consecutive indices share a prefix. A sum
    /// over any suffix of a Boolean table then cancels whole subtrees and
    /// needs at most one affine term per bit, even for a wide selector.
    pub fn eq_table(&mut self, p: &[Expr]) -> Vec<Expr> {
        let mut table = vec![Expr::lit(ONE)];
        for x in p.iter().rev() {
            let mut next = Vec::with_capacity(2 * table.len());
            for parent in table {
                let hi = self.mul(parent.clone(), x.clone());
                let lo = parent.add(&hi);
                // Keep Boolean branches as bits so later products use AND.
                let lo = if self.bit(&lo) {
                    lo
                } else {
                    Expr::pair(&self.field(lo))
                };
                next.extend([lo, hi]);
            }
            table = next;
        }
        table
    }

    // De Morgan keeps the output affine in a single AND result. Expanding
    // a + b + ab at every level would retain every previous input.
    fn or(&mut self, a: Expr, b: Expr) -> Expr {
        self.mul(a.plus_one(), b.plus_one()).plus_one()
    }

    /// For a little-endian count, return count > 2^i for each bit below
    /// the top bit. Equality is excluded, including at exact powers of two.
    pub fn above_powers_of_two(&mut self, bits: &[Expr]) -> Vec<Expr> {
        let mut flags = vec![Expr::default(); bits.len().saturating_sub(1)];
        // Bit i matches the threshold, and a lower bit makes it strict.
        let mut lower = Expr::default();
        for i in 1..flags.len() {
            lower = self.or(lower, bits[i - 1].clone());
            flags[i] = self.mul(lower.clone(), bits[i].clone());
        }
        // Any higher bit suffices, independently of bit i.
        let mut higher = Expr::default();
        for i in (0..flags.len()).rev() {
            higher = self.or(higher, bits[i + 1].clone());
            flags[i] = self.or(higher.clone(), flags[i].clone());
        }
        flags
    }

    pub fn dot(&mut self, a: &[Expr], b: &[Expr]) -> Expr {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).fold(Expr::default(), |v, (a, b)| {
            v.add(&self.mul(a.clone(), b.clone()))
        })
    }
}
pub(super) fn wires(start: usize, n: usize) -> Vec<WordSource> {
    (start..start + n).map(|i| W(i as u32)).collect()
}
pub(super) fn port(tag: u64, parts: &[&[WordSource]]) -> Vec<WordSource> {
    std::iter::once(C(tag))
        .chain(parts.iter().flat_map(|p| p.iter().cloned()))
        .collect()
}
pub(super) fn sum(x: &[Expr]) -> Expr {
    x.iter().fold(Expr::default(), |a, x| a.add(x))
}
pub(super) fn encode(x: &[Expr], f: impl Fn(usize) -> u64) -> Expr {
    x.iter().enumerate().fold(Expr::default(), |acc, (i, v)| {
        acc.add(&v.clone().scale(E::new(f(i), 0)))
    })
}
pub(super) fn table(b: &mut Builder, x: &WordSource, n: usize) -> Vec<Expr> {
    let bits = b.bits(x, n);
    b.eq_table(&bits)
}
pub(super) fn packed(b: &mut Builder, v: &[Expr]) -> Vec<WordSource> {
    v.iter().cloned().flat_map(|e| b.field(e)).collect()
}
pub(super) fn fields(words: &[WordSource]) -> Vec<Expr> {
    let (pairs, tail) = words.as_chunks::<2>();
    assert!(tail.is_empty());
    pairs.iter().map(|v| Expr::pair(v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "prover")]
    #[test]
    fn boolean_tables_stay_packed_and_select_one_entry() {
        for n in [1, 5, 6, 8] {
            let len = 1usize << n;
            let mut b = Builder::new(1, len);
            let flags = table(&mut b, &W(0), n);
            assert!(flags.iter().all(|flag| b.bit(flag)));
            for i in 0..len {
                // The header uses this suffix for the predicate used > i.
                assert!(sum(&flags[i + 1..]).0.terms.len() <= n);
            }
            let outputs = flags.into_iter().map(|flag| b.base(flag)).collect();
            let mut assembly = Assembly::default();
            let kernel = assembly.add("test", b.finish(None, outputs));
            let program = assembly.finish();
            let component = &program.components[1];
            // One input word and at most one witness bit per selector.
            assert!(component.frame_words() <= 1 + len.div_ceil(64));
            for i in 0..len {
                let input = [i as u64];
                let (frame, values) = kernel.run(&input, &[], |_, _| unreachable!()).unwrap();
                assert!(
                    values
                        .iter()
                        .enumerate()
                        .all(|(j, &v)| v == u64::from(j == i))
                );
                let mut rows = [vec![]];
                frame.emit(0, &mut rows);
                assert_eq!(rows[0][0], component.reference(&[&input]));
                assert!(component.satisfies(&rows[0][0]));
            }
            assert!(!component.satisfies(&component.reference(&[&[len as u64]])));
        }
    }

    #[cfg(feature = "prover")]
    #[test]
    fn power_flags_are_strict_at_every_boundary() {
        const N: usize = 24;
        let mut b = Builder::new(1, N);
        let bits = b.bits(&W(0), N + 1);
        let flags = b.above_powers_of_two(&bits);
        assert_eq!(flags.len(), N);
        assert!(flags.iter().all(|x| b.bit(x) && x.0.terms.len() <= 1));
        let outputs = flags.into_iter().map(|x| b.base(x)).collect();
        let mut assembly = Assembly::default();
        let kernel = assembly.add("test", b.finish(None, outputs));
        let program = assembly.finish();
        for count in (0..=N).flat_map(|i| {
            let n = 1u64 << i;
            [n - 1, n, n + 1]
        }) {
            let (frame, values) = kernel.run(&[count], &[], |_, _| unreachable!()).unwrap();
            for (i, value) in values.into_iter().enumerate() {
                assert_eq!(value, u64::from(count > 1 << i), "{count} > 2^{i}");
            }
            let mut rows = [vec![]];
            frame.emit(0, &mut rows);
            assert!(program.components[1].satisfies(&rows[0][0]));
        }
    }

    #[cfg(feature = "prover")]
    #[test]
    fn boolean_prefix_preserves_field_coordinates() {
        let mut b = Builder::new(3, 8);
        let bit = Expr::word(&b.slice(&W(0), 0, 1));
        let field = Expr::pair(&[W(1), W(2)]);
        let terms = b.eq_table(&[bit, field]);
        let mut assembly = Assembly::default();
        let outputs = packed(&mut b, &terms);
        let kernel = assembly.add("test", b.finish(None, outputs));
        for i in [0, 1] {
            let (_, limbs) = kernel.run(&[i, 7, 11], &[], |_, _| unreachable!()).unwrap();
            let mut expected = [0; 8];
            let j = 2 * i as usize;
            expected[j..j + 2].copy_from_slice(&[7 ^ 1, 11]);
            expected[j + 4..j + 6].copy_from_slice(&[7, 11]);
            assert_eq!(limbs, expected);
        }
    }

    #[test]
    fn bounded_addition_rejects_wraparound_and_incorrect_carry() {
        let mut b = Builder::new(3, 0);
        let x = wires(0, 3);
        b.check_sum(&x[0], &x[1], &x[2]);
        let component = b.finish(None, vec![]).component;
        let accepts = |a: u64, b: u64, s: u64| {
            let frame = component.reference(&[&[a], &[b], &[s]]);
            component.satisfies(&frame)
        };
        assert!(accepts(0x7fff_ffff, 1, 0x8000_0000));
        assert!(accepts(0xffff_fffe, 1, 0xffff_ffff));
        assert!(!accepts(0x7fff_ffff, 1, 0));
        assert!(!accepts(0xffff_ffff, 1, 0));
        assert!(!accepts(0xffff_ffff, 1, 1 << 32));
        assert!(!accepts(0, 0, 1));
    }

    #[cfg(feature = "prover")]
    #[test]
    fn bounded_products_and_sums_enforce_the_full_result() {
        let mut b = Builder::new(3, 2);
        let p = b.base_product(Expr::word(&W(0)), Expr::word(&W(1)), 40);
        let s = b.add_width(&p, &W(2), 40);
        let mut assembly = Assembly::default();
        let kernel = assembly.add("test", b.finish(None, vec![p, s]));
        let program = assembly.finish();
        let component = &program.components[1];
        let max = (1u64 << 40) - 1;
        for (x, y, z, valid) in [
            (1, max, 0, true),
            (1, max, 1, false),
            (1, max + 1, 0, false),
            (1 << 24, 1 << 9, 1, true),
            (1 << 24, 1 << 16, 0, false),
            (0, u64::MAX, max, true),
        ] {
            let (frame, result) = kernel.run(&[x, y, z], &[], |_, _| unreachable!()).unwrap();
            if valid {
                let p = (crate::K(x) * crate::K(y)).0;
                assert_eq!(result, [p, p + z]);
            }
            let mut rows = [vec![]];
            frame.emit(0, &mut rows);
            assert_eq!(component.satisfies(&rows[0][0]), valid, "{x} {y} {z}");
        }
    }

    #[cfg(feature = "prover")]
    #[test]
    fn masked_messages_keep_both_limbs_and_an_odd_tail() {
        let mut b = Builder::with_args(&[W(0), C(9), W(2), W(3)], 4);
        let on = b.bits(&W(0), 1).pop().unwrap();
        let msg = b.masked_port(&on, 17, 21, &[W(2), W(3), C(9)]);
        let mut assembly = Assembly::default();
        let kernel = assembly.add("test", b.finish(None, msg));
        let program = assembly.finish();
        let component = &program.components[1];
        let (lo, hi) = (u64::MAX, 1 << 63);
        for (flag, expected) in [(0, [21, 0, 0, 0]), (1, [17, lo, hi, 9])] {
            let (frame, result) = kernel
                .run(&[flag, 9, lo, hi], &[], |_, _| unreachable!())
                .unwrap();
            assert_eq!(result, expected);
            let mut rows = [vec![]];
            frame.emit(0, &mut rows);
            assert!(component.satisfies(&rows[0][0]));
        }
    }

    #[cfg(feature = "prover")]
    #[test]
    fn windows_match_little_endian_bit_extraction() {
        let cases = [
            (0, 64),
            (8, 23),
            (60, 4),
            (61, 5),
            (32, 64),
            (64, 64),
            (99, 29),
        ];
        let mut b = Builder::new(2, cases.len());
        let words = wires(0, 2);
        let outputs = cases.map(|(start, n)| {
            let part = b.window(&words, start, n);
            b.base(part)
        });
        let kernel = Assembly::default().add("test", b.finish(None, outputs.to_vec()));
        let x = 0xfedcba9876543210_0123456789abcdefu128;
        let (_, result) = kernel
            .run(&[x as u64, (x >> 64) as u64], &[], |_, _| unreachable!())
            .unwrap();
        assert_eq!(
            result,
            cases.map(|(start, n)| ((x >> start) & ((1u128 << n) - 1)) as u64)
        );
    }

    #[cfg(feature = "prover")]
    #[test]
    fn runtime_images_match_the_affine_declaration() {
        use crate::dsl::build::{Image, images::FrameImages};
        let mut assembly = Assembly::default();
        let mut b = Builder::new(3, 0);
        let w = wires(0, 3);
        let field = Expr::pair(&w[..2]);
        let product = b.mul(field.clone().scale(E::new(37, 55)), Expr::word(&w[2]));
        let result = b.field(product);
        let flag = b.slice(&w[0], 1, 1);
        let high = b.slice(&w[1], 63, 1);
        let mask = b.mul(Expr::word(&flag), Expr::word(&high));
        let x = b.base(mask);
        b.right.push(port(11, &[&w]));
        b.left.push(port(13, &[&result, &[x]]));
        let kernel = assembly.add("test", b.finish(None, vec![]));
        let program = assembly.finish();
        let plan = FrameImages::new(&program.components);
        let mut frames = vec![vec![vec![0; 50]], vec![]];
        for args in [[1, 7, 12], [2, 1 << 63, u64::MAX], [17, 33, 91]] {
            let (f, _) = kernel.run(&args, &[], |_, _| unreachable!()).unwrap();
            f.emit(1, &mut frames);
        }
        let component = &program.components[1];
        let generated = plan.generate(&frames);
        let tuples = plan.tuples();
        let v = generated.view(&tuples);
        assert_eq!(v.components[0].stride.witness, 50);
        for row in &frames[1] {
            assert!(component.satisfies(row));
        }
        let expected = |image| {
            frames[1]
                .iter()
                .flat_map(|row| component.declaration().evaluate(image, row))
                .collect::<Vec<_>>()
        };
        for i in 0..3 {
            assert_eq!(v.images.boolean[i].as_ref(), expected(Image::Boolean(i)));
            assert_eq!(v.images.field[i].as_ref(), expected(Image::Field(i)));
        }
        assert_eq!(v.images.permutation[0].as_ref(), expected(Image::Left));
        assert_eq!(v.images.permutation[1].as_ref(), expected(Image::Right));
    }
}

#[cfg(feature = "prover")]
pub(super) fn permutation_frame(
    out: &mut [Vec<Vec<u64>>],
    id: usize,
    args: &[u64],
) -> crate::Result<Vec<u64>> {
    use crate::Error;
    if id != super::partition::PERM {
        return Err(Error::Statement("unexpected recursive permutation call"));
    }
    let input: [u64; 25] = args
        .try_into()
        .map_err(|_| Error::Statement("permutation input"))?;
    let mut value = input;
    keccak256::keccak_f(&mut value);
    out[id].push([value, input].concat());
    Ok(value.to_vec())
}
