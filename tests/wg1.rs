//! Compile and execute the actual generated WG1 in a downstream binary.
#![allow(dead_code)]
// Build the same component library here for DSL construction and in the
// downstream crate for executing generated advice calls.
extern crate self as wg1;
include!("fixtures/wg1/library.rs");
#[path = "fixtures/wg1/program.rs"]
mod program;

#[test]
fn discovery() {
    use std::{fs, path::Path, process::Command};
    let generated = program::build().emit_wg1("check");
    assert!(!generated.contains("::unused("));
    assert_eq!(generated.matches("::double(").count(), 1);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = repo.join("target/wg1-fixture");
    fs::create_dir_all(&dir).unwrap();
    fs::copy(repo.join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"
[package]
name = "wg1-fixture"
version = "0.0.0"
edition = "2024"
[workspace]
[dependencies]
rcs = {{ path = {:?} }}
[lib]
name = "wg1"
path = "library.rs"
[[bin]]
name = "check"
path = "main.rs"
"#,
            repo
        ),
    )
    .unwrap();
    fs::write(
        dir.join("library.rs"),
        include_str!("fixtures/wg1/library.rs"),
    )
    .unwrap();
    fs::write(dir.join("wg1.rs"), generated).unwrap();
    fs::write(
        dir.join("main.rs"),
        concat!(
            "#![allow(dead_code)]\n",
            include_str!("fixtures/wg1/program.rs"),
            "\n",
            include_str!("fixtures/wg1/check.rs")
        ),
    )
    .unwrap();
    let check = Command::new(env!("CARGO"))
        .current_dir(&dir)
        .args(["run", "--quiet", "--offline"])
        .arg("--target-dir")
        .arg(repo.join("target"))
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
}

#[test]
#[should_panic(expected = "advice argument width")]
fn reject_width_mismatch_at_build_time() {
    let mut b = Builder::new(Config::default(), &[4]);
    let x = b.input(0);
    double::apply(&mut b, [x]);
}

#[test]
#[should_panic(expected = "foreign component handle")]
fn reject_foreign_input_at_build_time() {
    let mut b = Builder::new(Config::default(), &[]);
    let x = Builder::new(Config::default(), &[6]).input(0);
    append::apply(&mut b, [x]);
}
