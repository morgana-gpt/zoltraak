use rcs::dsl::build::*;

#[component(wtns_inputs = [1, 64, 64], unconstr_inputs = [1])]
fn maybe_swap(b: &mut Builder) {
    let flip = b.wtns_input(0);
    let x = b.wtns_input(1);
    let y = b.wtns_input(2);
    if b.decide(b.unconstr_input(0)) {
        let zero = b.constant(1, &[0]);
        b.assert_and(flip, flip, zero);
        return b.wtns_return([x, y]);
    }
    if b.branch(flip) {
        return b.wtns_return([y, x]);
    }
    b.wtns_return([x, y]);
}

#[test]
fn private_hint_is_free_and_both_sides_of_branch_are_constrained() {
    for path in [&[true][..], &[false, true], &[false, false]] {
        let c = component_registry!(maybe_swap)
            .target(maybe_swap::ID)
            .preview(&(), path)
            .unwrap();
        let swap = path == [false, true];
        assert!(
            c.decisions()
                .iter()
                .map(|d| d.taken)
                .eq(path.iter().copied())
        );
        assert_eq!(c.witnesses().count(), 3);
        assert_eq!(c.boolean.rows.len(), 1);
        for flip in [0, 1] {
            for hint in [0, 1] {
                let w = c.reference(&[&[flip], &[42], &[17], &[hint]]);
                assert_eq!(c.satisfies(&w), flip == u64::from(swap));
                let expected = if swap { [17, 42] } else { [42, 17] };
                assert_eq!(c.evaluate_outputs(&w), expected.map(|n| Some(vec![n])));
            }
        }
    }
}

#[test]
fn preview_requires_exact_path_length() {
    let registry = component_registry!(maybe_swap);
    let target = || registry.target(maybe_swap::ID);
    assert!(target().preview(&(), &[false]).is_err());
    assert!(target().preview(&(), &[true, false]).is_err());
}

#[test]
fn equivalent_paths_keep_separate_relations() {
    // Both [false, false] and [true] constrain flip to zero and return [x, y].
    let program = component_registry!(maybe_swap)
        .target(maybe_swap::ID)
        .build(&())
        .unwrap();
    assert_eq!(program.paths(program.root), [0, 1, 2]);
    assert_eq!(program.components.len(), 3);
}

#[test]
#[should_panic(expected = "DAG decisions require one bit")]
fn reject_wide_hint() {
    #[component(unconstr_inputs = [2])]
    fn bad(b: &mut Builder) {
        b.decide(b.unconstr_input(0));
    }
    let _ = component_registry!(bad)
        .target(bad::ID)
        .preview(&(), &[true]);
}

#[advice(ordered)]
pub fn observe<S: Extend<u64>>(state: &mut S, n: u64) -> (u64, u64) {
    state.extend([n]);
    (n, n + 1)
}

#[component(wtns_inputs = [64])]
fn echo(b: &mut Builder) {
    b.wtns_return([b.wtns_input(0)]);
}

#[component(wtns_inputs = [1,64], unconstr_inputs = [1])]
fn select(b: &mut Builder) {
    let bit = b.wtns_input(0);
    let x = b.wtns_input(1);
    let [shared, local] = observe::apply(b, [x]);
    if b.decide(b.unconstr_input(0)) {
        let y = b.to_wtns(shared);
        b.assert_and(x, x, y);
        return b.wtns_return([y]);
    }
    observe::apply(b, [local]);
    if b.branch(bit) {
        let [y] = b.call_sync(rcs::id!(echo), &[x], [64]);
        return b.wtns_return([y]);
    }
    b.wtns_return([x]);
}

pub struct Target;
impl Program for Target {
    type Config = ();
    type State = Vec<u64>;
    type Inputs = [u64; 3];
    fn inputs() -> Self::Inputs {
        [0, 42, 0]
    }
    fn build() -> BuiltProgram {
        component_registry!(select = 4, echo = 7)
            .target(select::ID)
            .build(&())
            .unwrap()
    }
}

#[test]
fn incompatible_paths_are_rejected() {
    #[component(wtns_inputs = [1])]
    fn bad(b: &mut Builder) {
        if b.decide(b.wtns_input(0)) {
            b.wtns_return([b.wtns_input(0)]);
        } else {
            b.wtns_return([]);
            b.unconstr_return([b.wtns_input(0)]);
        }
    }
    assert!(component_registry!(bad).target(bad::ID).build(&()).is_err());
}

#[test]
fn sequential_tasklets_choose_one_writer() {
    use std::{fs, path::Path, process::Command};
    let p = Target::build();
    assert_eq!(p.paths(0), [0, 2, 3]);
    assert_eq!(p.paths(1), [1]);
    let code = p.emit_wg1::<()>();
    assert_eq!(code.matches("::observe::invoke_native").count(), 2);
    assert!(code.contains("let mut frame = [0u64;4]"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("target/dag-witness");
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name="dag-witness"
version="0.0.0"
edition="2024"
[features]
prover=["rcs/prover"]
[dependencies]
rcs={path="../..", default-features=false}
zoltraak-witness-runtime={path="../../witness-runtime"}
"#,
    )
    .unwrap();
    fs::write(src.join("wg1.rs"), code).unwrap();
    fs::write(src.join("wg2.rs"), p.emit_wg2()).unwrap();
    fs::write(
        src.join("main.rs"),
        r#"
extern crate self as dag;
extern crate self as program;
include!("../../../tests/dag.rs");
mod wg1;
mod wg2;
fn main() {
    let p = Target::build();
    #[cfg(feature="prover")]
    let key = rcs::Verifier::vspark(&p, Default::default()).unwrap();
    for (hint,bit,id) in [(0,0,0),(0,1,2),(1,0,3),(1,1,3)] {
        let mut log = vec![];
        let (records,out) = wg1::wg1(&mut log, &[bit,42,hint]);
        assert_eq!(out,[42]);
        assert_eq!(log,if hint == 1 { vec![42] } else { vec![42,43] });
        assert_eq!(records.len(), if id == 2 {2} else {1});
        let row = records.last().unwrap();
        assert_eq!(row.component,id);
        assert_eq!(row.inputs(), [bit,42]);
        assert_eq!(row.advice(), if id == 2 {vec![42,42]} else {vec![42]});
        let w = wg2::write(wg2::allocate(&records,1,&wg2::BalancedStaticScheduler));
        #[cfg(feature="prover")]
        {
            use rcs::verifier::{pack_wg2, Wg2};
            let mut st = rcs::Statement {
                counts: w.components.iter().map(|c| c.count as u32).collect(),
                // Default call tuple packs bit, x, result, target and terminator.
                left: vec![vec![bit | 42 << 1, 42 << 1, 4 << 1, 1 << 1]],
                right: vec![], log_inv_rate: 1,
            };
            let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
            let wg = Wg2 { components: &w.components, images: &w.images, tuple_bits: &wg2::TUPLE_BITS };
            let proof = key.prove_wg2(&st, &h, words, wg).unwrap();
            key.verify(&st, &h, &proof).unwrap();
            st.left[0][0] ^= 1;
            assert!(key.verify(&st, &h, &proof).is_err());
        }
        let r = w.components[id];
        assert_eq!(r.count,1);
        let start = r.base.witness;
        let mut words = w.images.witness[start..start+r.stride.witness].to_vec();
        let c = &p.components[id];
        assert!(c.satisfies(&words));
        let offset = c.witness.offset(c.witnesses().next().unwrap().location);
        words[offset/64] ^= 1<<(offset%64);
        assert_eq!(c.satisfies(&words), hint == 1);
    }
}
"#,
    )
    .unwrap();
    let run = Command::new(env!("CARGO"))
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .args(["run", "--offline", "--quiet"])
        .args(cfg!(feature = "prover").then_some("--features=prover"))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
