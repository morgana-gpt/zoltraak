//! Compile and execute the actual generated WG1 in a downstream binary.
mod fixtures;

#[test]
fn discovery() {
    use std::{fs, path::Path, process::Command};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo = |args: &[&str]| {
        Command::new(env!("CARGO"))
            .current_dir(repo)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args(args)
            .output()
            .unwrap()
    };
    let run = |args: &[&str]| {
        let output = cargo(args);
        assert!(
            output.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    // Switch back while all generated files and Cargo artifacts are still
    // warm. RAM and arithmetic specialize the same helpers at different widths.
    for name in ["ram", "left_shift", "arithmetic", "ram"] {
        run(&["xtask", "codegen", name]);
        run(&[
            "test",
            "--locked",
            "--quiet",
            "--manifest-path",
            &format!("examples/{name}/Cargo.toml"),
        ]);
    }

    // Use a private copy so that editing a kernel never affects the examples.
    let fixture = repo.join("target/wg1-freshness");
    for name in ["left_shift-affine-kernels", "left_shift-wg1-witness"] {
        let src = repo.join(".local").join(name);
        let dst = fixture.join(name);
        for file in fs::read_to_string(src.join(".generated-files"))
            .unwrap()
            .lines()
        {
            let path = dst.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            if file.ends_with("Cargo.toml") {
                // This fixture is one level deeper. Leave paths between generated
                // packages alone and adjust only paths back to the repository.
                let root = if file == "Cargo.toml" {
                    "\"../.."
                } else {
                    "\"../../.."
                };
                let manifest = fs::read_to_string(src.join(file)).unwrap();
                fs::write(path, manifest.replace(root, &format!("{root}/.."))).unwrap();
            } else {
                fs::copy(src.join(file), path).unwrap();
            }
        }
    }
    let check = [
        "check",
        "--locked",
        "--manifest-path",
        "target/wg1-freshness/left_shift-wg1-witness/Cargo.toml",
    ];
    run(&check);
    let kernel = fixture
        .join("left_shift-affine-kernels/kernel_rcs__dsl__build__helpers__shift__keep/src/lib.rs");
    let original = fs::read_to_string(&kernel).unwrap();
    let keep = "::rcs::dsl::build::helpers::shift::keep::native";
    let changed = original.replace(keep, &format!("!{keep}"));
    assert_ne!(original, changed);
    fs::write(kernel, changed).unwrap();
    let stale = cargo(&check);
    assert!(!stale.status.success());
    let error = String::from_utf8_lossy(&stale.stderr);
    assert!(
        error.contains("stale generated matrices, run `cargo xtask codegen left_shift`"),
        "{error}"
    );
}

#[test]
fn loop_context_and_exit_use_their_own_signatures() {
    use std::{fs, path::Path};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = repo.join("target/loop-witness");
    let src = fixture.join("src");
    fs::create_dir_all(src.join("bin")).unwrap();
    // Build the EVM program downstream so rcs has no dependency on evm.
    fs::write(src.join("loops.rs"), include_str!("wg1/loops.rs")).unwrap();
    fs::write(src.join("main.rs"), include_str!("wg1/check_loops.rs")).unwrap();
    fs::write(
        src.join("bin/wg1.rs"),
        r#"
#[path = "../loops.rs"]
mod loops;
use rcs::dsl::build::Program;
fn main() {
    let p = loops::Target::build();
    std::fs::write("src/kernels.rs", p.emit_kernels()).unwrap();
    std::fs::write("src/wg1.rs", p.emit_wg1::<evm::Evm>()).unwrap();
    std::fs::write("src/wg2.rs", p.emit_wg2()).unwrap();
}
"#,
    )
    .unwrap();
    let features = if cfg!(feature = "prover") {
        "extract,prover"
    } else {
        "extract"
    };
    for bin in ["wg1", "loop-witness"] {
        fixtures::run(&fixture, bin, features);
    }
}
