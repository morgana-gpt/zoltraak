//! Compile and execute the actual generated WG1 in a downstream binary.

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
            "{args:?}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(&["xtask", "codegen"]);
    let generated = fs::read_to_string(repo.join(".local/wg1-witness/src/lib.rs")).unwrap();
    assert!(!generated.contains("::unused("));
    assert!(!generated.contains("ProgramState"));
    assert_eq!(generated.matches("::double(").count(), 1);
    assert_eq!(generated.matches("::wg1::reorder(").count(), 1);
    assert_eq!(generated.matches("::bits128::split(").count(), 1);
    assert!(generated.contains("::bits128::shift_down("));
    run(&[
        "test",
        "--locked",
        "--quiet",
        "--manifest-path",
        "examples/wg1/Cargo.toml",
    ]);
}
