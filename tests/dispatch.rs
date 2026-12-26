// A shared implementation selected by an opcode in the authenticated arguments.
use rcs::dsl::build::*;

pub struct Opcodes;
impl Config for Opcodes {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

impl CallConvention for Opcodes {
    fn accept(b: &mut Builder<Self>, ids: ComponentIds<'_>, args: &[AffineUN]) -> AffineUN {
        assert_eq!(ids.ranges(), &[(8, 11)]);
        assert_eq!(ids.iter().collect::<Vec<_>>(), [8, 9, 10, 11]);
        assert!(ids.contains(10) && !ids.contains(12));
        let opcode = args[0];
        // The two low bits select a variant. All other bits must match 8.
        let mask = b.constant(64, &[!3]);
        let base = b.constant(64, &[8]);
        b.assert_and(opcode, mask, base);
        opcode
    }
}

#[component(wtns_inputs = [64])]
pub fn operation(b: &mut Builder<Opcodes>) {
    b.wtns_return([b.component_id()]);
}

#[component(unconstr_inputs = [64])]
fn direct(b: &mut Builder<Opcodes>) {
    let id = b.to_wtns(b.unconstr_input(0));
    let results = b.call_sync(id, &[id], [64]);
    b.unconstr_return(results);
}

#[derive(Default)]
pub struct State;
component_registry!(ALU: [operation, operation = 10..=11, operation = 8, operation = 9..=10]);
component_registry!(DIRECT: [direct = 4, ...ALU, operation]);

pub struct Target;
impl Program for Target {
    type Config = Opcodes;
    type State = State;
    type Inputs = [u64; 1];
    fn build() -> BuiltProgram {
        DIRECT.target(direct::ID).build(&Opcodes).unwrap()
    }
    fn inputs() -> Self::Inputs {
        [11]
    }
}

#[test]
fn aliases_share_one_body_and_authenticate_the_actual_opcode() {
    const ID: usize = literal_id!(DIRECT; operation);
    assert_eq!(ID, 8);
    assert_eq!(DIRECT.len(), 2);
    assert_eq!(DIRECT.names::<2>(), ["direct", "operation"]);
    let p = DIRECT.target(operation::ID).build(&Opcodes).unwrap();
    assert_eq!(p.root, 1);
    assert_eq!(p.components.len(), 2);
    let op = &p.components[1];
    for id in 7..=12 {
        assert_eq!(op.satisfies(&[id]), (8..=11).contains(&id));
        assert_eq!(
            op.declaration().evaluate(Image::Right, &[id]),
            [id, id, id, 1]
        );
    }
}

#[test]
fn distinct_components_cannot_claim_the_same_opcode() {
    let bad = component_registry!(...ALU, direct = 11..=17);
    assert!(bad.target(direct::ID).build(&Opcodes).is_err());
}

#[test]
fn automatic_ids_skip_whole_ranges_and_merge_repeated_bundles() {
    #[component]
    fn other(_: &mut Builder<Opcodes>) {}
    component_registry!(AUTO: [other, direct, other, direct = 0..=1_000_000, direct = 2_000_000]);
    assert_eq!(literal_id!(AUTO; other), 1_000_001);
    assert_eq!(literal_id!(AUTO; direct), 0);
    let p = AUTO.target(other::ID).build(&Opcodes).unwrap();
    assert_eq!(
        p.component_ids(0).ranges(),
        &[(0, 1_000_000), (2_000_000, 2_000_000)]
    );
    assert_eq!(p.component_ids(1).single(), Some(1_000_001));
    assert!(
        p.emit_wg1::<Opcodes>()
            .contains("0..=1000000 | 2000000 => 0")
    );
}

#[test]
fn reject_out_of_width_and_empty_ranges() {
    struct Tiny;
    impl Config for Tiny {
        type Metadata = ();
        const WORD_BITS: usize = 64;
        const COMPONENT_ID_BITS: usize = 3;
        const FIELD_BITS: usize = 128;
    }
    #[component]
    fn op(_: &mut Builder<Tiny>) {}
    let valid = component_registry!(op = 4..=7);
    assert!(valid.target(op::ID).build(&Tiny).is_ok());
    let large = component_registry!(op = 4..=8);
    assert!(large.target(op::ID).build(&Tiny).is_err());
    let start = 5;
    let empty = component_registry!(op = start..=4);
    assert!(empty.target(op::ID).build(&Tiny).is_err());
}

#[test]
#[should_panic(expected = "multiple dispatch IDs require CallConvention::accept")]
fn default_convention_requires_a_single_id() {
    #[component(wtns_inputs = [])]
    fn plain(b: &mut Builder) {
        b.wtns_return([]);
    }
    component_registry!(plain = 1, plain = 2)
        .target(plain::ID)
        .build(&())
        .unwrap();
}

#[advice(ordered)]
pub fn enqueue_pair<S: SpawnExt<64>>(state: &mut S, target: U<64>) {
    if target.words()[0] == 2 {
        state.spawn(U::from_words([12]), &[]);
    } else if target.words()[0] > 1 {
        state.spawn(target, &[0]);
        state.spawn(target, &[1]);
    }
}

#[component(unconstr_inputs = [64])]
pub fn schedule(b: &mut Builder<Opcodes>) {
    let target = b.to_wtns(b.unconstr_input(0));
    enqueue_pair::apply(b, [target]);
}

#[test]
fn generated_dispatch_uses_ids_and_records_dense_indices() {
    use std::{fs, path::Path, process::Command};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = repo.join("target/alias-witness");
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name="alias-witness"
version="0.0.0"
edition="2024"
[dependencies]
rcs={path="../..",default-features=false}
zoltraak-witness-runtime={path="../../witness-runtime"}
"#,
    )
    .unwrap();
    fs::write(
        src.join("main.rs"),
        r#"
extern crate self as dispatch;
extern crate self as program;
include!("../../../tests/dispatch.rs");
mod wg1;
mod wg2;
fn main() {
    assert_eq!(wg1::COMPONENT_IDS[1].1,8);
    for id in 8..=11 {
        assert_eq!(wg1::component_index(id),1);
        assert_eq!(wg1::target(id).words(),[id as u64]);
        let (records,[value])=wg1::wg1(&mut State,&[id as u64]);
        assert_eq!(value,id as u64);
        assert_eq!(records.len(),2);
        assert_eq!(records.iter().filter(|r|r.component==1).count(),1);
        let written=wg2::write(wg2::allocate(&records,1,&wg2::BalancedStaticScheduler));
        let left=written.components[0].base.permutation[0];
        let right=written.components[1].base.permutation[1];
        assert_eq!(written.images.permutation[0][left..left+4], [value,value,value,1]);
        assert_eq!(written.images.permutation[1][right..right+4], [value,value,value,1]);
        let (records,[result])=wg1::wg1_at(&mut State,id,&[value]);
        assert_eq!(result,value);
        assert_eq!(records[0].component,1);
    }
    assert!(std::panic::catch_unwind(||wg1::component_index(7)).is_err());
    for id in 12..=15 {
        let (records, []) = wg1::wg1_at::<0>(&mut State, 12, &[id]);
        assert_eq!(records.len(), 3);
        assert!(records.iter().all(|r| r.component == 2));
        assert_eq!(records[1].inputs(), &[0]);
        assert_eq!(records[2].inputs(), &[1]);
    }
    // Reject an invalid width, an unknown ID and a job requiring a reply.
    for id in [2, 7, 8] {
        assert!(std::panic::catch_unwind(||wg1::wg1_at::<0>(&mut State,12,&[id])).is_err());
    }
}
"#,
    )
    .unwrap();
    {
        let p = component_registry!(...DIRECT, schedule = 12..=15)
            .target(direct::ID)
            .build(&Opcodes)
            .unwrap();
        fs::write(src.join("wg1.rs"), p.emit_wg1::<Opcodes>()).unwrap();
        fs::write(src.join("wg2.rs"), p.emit_wg2()).unwrap();
        let result = Command::new(env!("CARGO"))
            .current_dir(&dir)
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args(["run", "--offline", "--quiet"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
