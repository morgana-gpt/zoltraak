//! Compile a writer for deliberately inconsistent advice without changing the example.
use rcs::dsl::build::{Advice, Builder, Image, component, component_registry, scoped};
use std::{fs, path::Path, process::Command};

#[component(unconstr_inputs = [128])]
fn check(b: &mut Builder) {
    let x = b.to_wtns(b.unconstr_input(0));
    let [z] = b.advise(
        Advice {
            path: "must_never_run_in_wg2",
            stateful: true,
            widths: vec![],
        },
        [],
        [],
        [128],
    );
    let z = b.to_wtns(z);
    b.assert_and(x, x, z);
    b.assert_field_mul(x, x, z);
    // The second tuple is ready earlier. Logical position must still win.
    b.left(&[z]);
    b.left(&[x]);
}

#[component]
fn empty(_: &mut Builder) {}

#[component(unconstr_inputs = [3, 65])]
fn private_chain(b: &mut Builder) {
    let advice = |path, stateful| Advice {
        path,
        stateful,
        widths: vec![],
    };
    let [secret] = b.advise(advice("must_never_run_in_wg2", true), [], [], [21]);
    let [sum, ignored] = b.advise(
        advice("combine", false),
        [b.unconstr_input(1), secret],
        [65, 21],
        [64, 64],
    );
    b.unconstr_return([ignored]);
    let sum = b.to_wtns(sum);
    b.right(&[sum]);
}

fn lane(b: &mut Builder<impl rcs::dsl::build::Config>, i: usize) {
    let x = b.to_wtns(b.unconstr_input(i));
    let y = b.and(x, x);
    b.left(&[x, y]);
    b.right(&[y, x]);
}

#[scoped]
fn pair(b: &mut Builder) {
    lane(b, 0);
    lane(b, 1);
}

#[scoped]
fn three(b: &mut Builder) {
    pair(b);
    lane(b, 2);
}

#[component(unconstr_inputs = [3, 4, 21, 63, 65, 129, 8])]
fn padded(b: &mut Builder) {
    three(b);
    for i in 3..7 {
        lane(b, i);
    }
}

#[test]
fn advised_c_is_preserved_even_when_wrong() {
    let registry = component_registry!(check = 0, empty = 1, private_chain = 2, padded = 3);
    let program = registry.target(check::ID).build(&()).unwrap();
    let chain = &program.components[2];
    assert_eq!(chain.witness.bits, 64);
    assert_eq!(chain.witnesses().count(), 1);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("target/wg2-advised");
    fs::create_dir_all(fixture.join("src")).unwrap();
    fs::write(
        fixture.join("Cargo.toml"),
        r#"
[package]
name = "wg2-advised"
version = "0.0.0"
edition = "2024"
[dependencies]
zoltraak-witness-runtime = { path = "../../witness-runtime" }
"#,
    )
    .unwrap();
    let c = &program.components[3];
    // The four 4-bit slots form a 16-bit bag ahead of the two 8-bit leaves.
    let offsets: Vec<_> = c
        .witnesses()
        .map(|x| c.witness.offset(x.location))
        .collect();
    assert_eq!(offsets[12], offsets[0] + 16);
    let w = c.reference(&[
        &[7],
        &[15],
        &[0x1fffff],
        &[u64::MAX >> 1],
        &[5, 1],
        &[9, 8, 1],
        &[0xa5],
    ]);
    assert!(c.satisfies(&w));
    let d = c.declaration();
    let maps = program.lower_vspark();
    let mut checks = format!("assert_eq!(&*images.witness, &{w:?});\n");
    for (dest, image) in [
        ("boolean[0]", Image::Boolean(0)),
        ("boolean[1]", Image::Boolean(1)),
        ("boolean[2]", Image::Boolean(2)),
        ("permutation[0]", Image::Left),
        ("permutation[1]", Image::Right),
    ] {
        let expected = d.evaluate(image, &w);
        assert_eq!(maps.evaluate(3, image, &w), expected);
        checks.push_str(&format!("assert_eq!(&*images.{dest}, &{expected:?});\n"));
    }
    let main = r#"
extern crate self as combine;
pub fn invoke([x,y]: [&[u64];2], [sum,other]: [&mut [u64];2]) {
    assert_eq!(x, &[40, 1]);
    assert_eq!(y, &[2]);
    sum[0] = x[0] + y[0];
    other[0] = 123;
}
fn main() {
    use zoltraak_witness_runtime::discovery::RecordSink;
    let records = [
        Instance::new(1, &[], &[]),
        Instance::new(2, &[99, 40, u64::MAX], &[2 | (1 << 21)]),
        Instance::new(0, &[1,0], &[7,8]),
    ];
    let result = write(allocate(&records, 2, &BalancedStaticScheduler));
    assert_eq!(result.components[1].count, 1);
    let mut groups = [Records::default(), Records::default(), Records::default()];
    for (group, r) in [0, 2, 2].into_iter().zip(&records) {
        groups[group].record(r.component, r.inputs(), r.advice());
    }
    let grouped = write_groups(&groups, None, |jobs| {
        for job in jobs.iter_mut().rev() { job.run() }
    });
    assert_eq!(grouped.components, result.components);
    assert_eq!(grouped.images, result.images);
    // A component with no inputs, advice or output words still has a count.
    groups[0].record(1, &[], &[]);
    groups[2].clear();
    groups[2].record(0, &[3,4], &[5,6]);
    let changed = write_groups(&groups, Some(grouped), |jobs| jobs.iter_mut().for_each(Job::run));
    assert_eq!(changed.components.map(|c| c.count), [1,2,0,0]);
    assert_eq!(&*changed.images.witness, &[3,4,5,6]);
    assert!(changed.images.permutation[1].is_empty());
    let images = result.images;
    assert_eq!(&*images.witness, &[1,0,7,8,42]);
    assert_eq!(&*images.permutation[1], &[42]);
    for abc in [&images.boolean, &images.field] {
        assert_eq!(&*abc[0], &[1,0]);
        assert_eq!(&*abc[1], &[1,0]);
        assert_eq!(&*abc[2], &[7,8]);
    }
    assert_eq!(&*images.permutation[0], &[7,8,1,0]);

    let m = u64::MAX;
    let mixed = [Instance::new(3, &[m,m,m,m,5,m,9,8,m,0xa5], &[])];
    let images = write(allocate(&mixed, 1, &BalancedStaticScheduler)).images;
    // CHECK_MIXED
}
"#;
    fs::write(
        fixture.join("src/main.rs"),
        program.emit_wg2() + &main.replace("// CHECK_MIXED", &checks),
    )
    .unwrap();
    let output = Command::new(env!("CARGO"))
        .current_dir(&fixture)
        .args(["run", "--offline", "--quiet"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
