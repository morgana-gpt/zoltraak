//! Compile a writer for deliberately inconsistent advice without changing the example.
use rcs::dsl::build::{Advice, Builder, component, component_registry};
use std::{fs, path::Path, process::Command};

#[component(inputs = [7])]
fn check(b: &mut Builder) {
    let x = b.input(0);
    let [z] = b.advise(
        Advice {
            path: "must_never_run_in_wg2",
            stateful: true,
            widths: vec![],
        },
        [],
        [],
        [7],
    );
    b.assert_and(x, x, z);
    b.assert_field_mul(x, x, z);
    // The second tuple is ready earlier. Logical position must still win.
    b.left(99, &[z]);
    b.left(99, &[x]);
}

#[component(inputs = [])]
fn empty(_: &mut Builder) {}

#[test]
fn advised_c_is_preserved_even_when_wrong() {
    let registry = component_registry!(check = 0, empty = 1);
    let program = registry.target(check::ID).build(&()).unwrap();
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
    let main = r#"
fn main() {
    let records = [
        Instance { component: 1, inputs: vec![], advice: vec![] },
        Instance { component: 0, inputs: vec![1,0], advice: vec![7,8] },
    ];
    let result = write(allocate(&records, 2, &BalancedStaticScheduler));
    assert_eq!(result.components[1].count, 1);
    let images = result.images;
    assert_eq!(&*images.witness, &[1,0,7,8]);
    for abc in [&images.boolean, &images.field] {
        assert_eq!(&*abc[0], &[1,0]);
        assert_eq!(&*abc[1], &[1,0]);
        assert_eq!(&*abc[2], &[7,8]);
    }
    assert_eq!(&*images.permutations[0][0], &[7,8,1,0]);
}
"#;
    fs::write(fixture.join("src/main.rs"), program.emit_wg2() + main).unwrap();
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
