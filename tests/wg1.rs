//! Compile and execute the actual generated WG1 in a downstream binary.
#![allow(dead_code)]
#[path = "fixtures/wg1/library.rs"]
mod library;
use library::{append, double};
use rcs::dsl::build::{Builder, Config};

#[test]
fn discovery() {
    use std::{fs, path::Path, process::Command};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO"))
            .current_dir(repo)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(&["xtask", "codegen"]);
    let generated = fs::read_to_string(repo.join(".local/wg1-witness/src/lib.rs")).unwrap();
    assert!(!generated.contains("::unused("));
    assert!(!generated.contains("ProgramState"));
    assert_eq!(generated.matches("::double(").count(), 1);
    run(&[
        "run",
        "--locked",
        "--quiet",
        "--manifest-path",
        "tests/fixtures/wg1/runner/Cargo.toml",
    ]);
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
