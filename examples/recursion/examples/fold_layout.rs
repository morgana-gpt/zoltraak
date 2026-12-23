//! Isolate word vs bit columns in the fixed recursion tensor. This measures
//! matrix operations. Each layout proves the same sixteen two-signature leaf
//! executions, using the same public payload and packed words under its own
//! tensor key. The control widens only the column axis. The expanded case
//! additionally rewrites native field and tuple terms as weighted bits.
//!
//! The verifier circuit still describes the original key. This experiment
//! stops at verified matrix openings and makes no end-to-end migration claim.
//! Run after generating the recursion crates with cargo xtask codegen recursion.
//! cargo run --release --locked --manifest-path examples/recursion/Cargo.toml --example fold_layout
use rcs::{
    E, Result, Statement, Verifier,
    programs::aggregate::AggregateProgram,
    verifier::{Component, FoldChild, Header, Program, View},
};
use recursion::{Part, application, fixture, witness};
use std::time::Instant;

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

fn first_word(c: &Component) -> Option<u32> {
    match (c.view, c.boolean_words) {
        (View::Word, _) => Some(0),
        (View::Bit, words) => words.map(|n| n * 64),
    }
}

// Existing bit columns stay put. Each native suffix starts immediately after
// the bit prefix and becomes a sequence of 64-bit blocks in the new view.
fn bit_column(c: &Component, col: u32) -> Option<u32> {
    let base = first_word(c)?;
    Some(base + col.checked_sub(base)? * 64)
}

fn expand(src: &Program) -> Program {
    let mut p = src.clone();
    p.tensor.clear();
    let mut ends = vec![0u32; src.components.len()];
    let mut native = 0;
    for &e in &src.tensor {
        let i = e.component as usize;
        if let Some(start) = e.column.and_then(|x| bit_column(&src.components[i], x)) {
            ends[i] = ends[i].max(start + 64);
            native += 1;
        }
    }
    let end = *ends.iter().max().unwrap();
    p.input_bits = p.input_bits.max(end.next_power_of_two().ilog2() as u8);
    p.tensor.reserve(src.tensor.len() + native * 63);
    for (c, end) in p.components.iter_mut().zip(ends) {
        if end > 0 {
            c.view = View::Bit;
            // The last tile can extend beyond the last referenced word.
            // Make padding part of the same view as the rest of the frame.
            c.boolean_words = Some(1 << (p.input_bits - 6));
        }
    }
    for &e in &src.tensor {
        let i = e.component as usize;
        let Some(start) = e.column.and_then(|x| bit_column(&src.components[i], x)) else {
            p.tensor.push(e);
            continue;
        };
        let [lo, hi] = e.coefficient;
        let weight = E::new(lo, hi);
        for j in 0..64 {
            let w = weight * E::new(1 << j, 0);
            let mut bit = e;
            bit.column = Some(start + j);
            bit.coefficient = [w.c0, w.c1];
            p.tensor.push(bit);
        }
    }
    println!(
        "native terms={native} original={} expanded={}",
        src.tensor.len(),
        p.tensor.len()
    );
    p
}

struct Leaf {
    statement: Statement,
    header: Header,
    words: Vec<u64>,
}

fn leaf(app: &AggregateProgram, start: usize) -> Result<Leaf> {
    let data = fixture::batch_from(start, 2);
    let pairs: Vec<_> = data.iter().map(|(c, _)| c.words()).collect();
    let parts: Vec<_> = data.iter().map(|(_, s)| Part::Signature(s)).collect();
    let w = witness(app, &pairs, &parts)?;
    let (statement, header, words) = app.pack_prepared(&pairs, &w.prepared, w.images(), 2)?;
    Ok(Leaf {
        statement,
        header,
        words,
    })
}

// Only the local addressing changes. The same physical witness bytes and
// public tuples go through the ordinary prover for all three layouts.
fn child(v: &Verifier, original: &Program, l: &Leaf) -> Result<FoldChild> {
    let mut h = l.header.clone();
    for t in &mut h.tiles {
        let i = t.component as usize;
        if original.components[i] != v.program().components[i]
            && let Some(start) = bit_column(&original.components[i], t.local.offset as u32)
        {
            t.local.offset = u64::from(start);
            t.local.free_bits += 6;
        }
    }
    let proof = v.prove(&l.statement, &h, &l.words)?;
    let fresh = v.child_obligations(&l.statement, &h, &proof)?;
    Ok(FoldChild {
        inherited: v.empty_matrix_pair()?,
        fresh,
    })
}

fn run(name: &str, original: &Program, p: Program, leaves: &[Leaf], trials: usize) -> Result<()> {
    println!("{name}: x={} entries={}", p.input_bits, p.tensor.len());
    let v = Verifier::naive(p)?;
    let children = leaves
        .iter()
        .map(|l| child(&v, original, l))
        .collect::<Result<Vec<_>>>()?;
    println!("{name}: children={}", children.len());
    let start = Instant::now();
    v.decide_fresh(&children[0].fresh.tensor)?;
    println!(
        "fresh decision {:.3} ms",
        start.elapsed().as_secs_f64() * 1000.
    );
    let mut times = [vec![], vec![], vec![]];
    for i in 0..=trials {
        let t = Instant::now();
        let proof = v.prove_child_fold(&children)?;
        let a = Instant::now();
        let out = v.fold_children(&children, &proof)?;
        let b = Instant::now();
        v.decide_pair(&out)?;
        let c = Instant::now();
        let ms = [a - t, b - a, c - b].map(|d| d.as_secs_f64() * 1000.);
        println!("{name} {i} {:.3?} proof={}", ms, proof.len());
        if i > 0 {
            for (v, t) in times.iter_mut().zip(ms) {
                v.push(t);
            }
        }
    }
    let median = times.map(|mut a| {
        a.sort_by(f64::total_cmp);
        a[trials / 2]
    });
    println!("{name} median ms [fold prover, fold verifier, decision] {median:.3?}");
    Ok(())
}

fn main() -> Result<()> {
    parallel::set_num_threads(10);
    parallel::init();
    let app = application()?;
    let p = app.verifier.program();
    let leaves = (0..16)
        .map(|i| leaf(&app, 2 * i))
        .collect::<Result<Vec<_>>>()?;
    let bits = expand(p);
    let mut wide = p.clone();
    wide.input_bits = bits.input_bits;
    run("original", p, p.clone(), &leaves, 5)?;
    run("wide", p, wide, &leaves, 5)?;
    run("bits", p, bits, &leaves, 5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcs::{
        dsl::build::{Builder, component, component_registry},
        verifier::{Channel, Entry},
        vspark::Matrix,
    };

    const SCALE: E = E::new(3, 5);

    #[component(unconstr_inputs = [128, 128])]
    fn scaled_product(b: &mut Builder) {
        let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
        let a = b.field_scale(x, SCALE);
        let z = b.field_mul(a, y);
        b.left(&[z]);
    }

    #[test]
    fn field_operand_matches_affine_lowering() {
        let built = component_registry!(scaled_product)
            .target(scaled_product::ID)
            .build(&())
            .unwrap();
        let sparse = built.lower_sparse(Default::default()).unwrap();
        let maps = built.lower_vspark();
        assert!(
            maps.dictionary
                .entries()
                .any(|(_, m)| matches!(m, Matrix::MulPower(k) if *k != 0))
        );

        // The same scaled operand expressed in the two native base-field limbs.
        let mut native = sparse.clone();
        native.components[0].view = View::Word;
        native.components[0].boolean_words = None;
        native.tensor = [SCALE, SCALE * E::new(0, 1)]
            .into_iter()
            .enumerate()
            .map(|(i, w)| Entry {
                channel: Channel::A,
                row: 0,
                column: Some(i as u32),
                component: 0,
                coefficient: [w.c0, w.c1],
            })
            .collect();
        let operand = |p: &Program| {
            let mut terms = p
                .tensor
                .iter()
                .filter(|e| e.channel == Channel::A)
                .map(|e| (e.column, e.coefficient))
                .collect::<Vec<_>>();
            terms.sort_unstable();
            terms
        };
        assert_eq!(operand(&sparse).len(), 128);
        assert_eq!(operand(&sparse), operand(&expand(&native)));
    }
}
