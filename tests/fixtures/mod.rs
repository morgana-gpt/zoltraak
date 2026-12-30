use std::{path::Path, process::Command};

pub fn run(dir: &Path, bin: &str, features: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new(env!("CARGO"))
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .args(["run", "--locked", "--offline", "--quiet", "--manifest-path"])
        .arg(root.join("tests/fixtures/Cargo.toml"))
        .args(["--bin", bin, "--features", features])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{bin}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
