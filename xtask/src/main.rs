//! Discover programs without linking them into xtask. Cargo compiles the same
//! driver against just the selected program and its transitive dependencies.
mod incremental;
mod review;
mod snapshot;
use std::{
    env,
    fs::{self, File},
    io,
    path::Path,
    process::Command,
};

fn programs(root: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root.join("examples"))? {
        let entry = entry?;
        if !entry.path().join("program/Cargo.toml").is_file() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| io::Error::other("non-UTF8 program name"))?;
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(io::Error::other(format!("invalid example name {name:?}")));
        }
        names.push(name);
    }
    names.sort();
    Ok(names)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(cache) = env::var_os(incremental::CACHE_ENV) {
        return incremental::rustc(cache).map_err(Into::into);
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let names = programs(root)?;
    let mut args = env::args_os().skip(1);
    let usage = format!(
        "Usage: cargo xtask review-docs\n       cargo xtask test-block\n       cargo xtask codegen [<program> [--generated-vspark]] (programs: {})\n       cargo xtask inc-build <program> [--regenerate] [-- <cargo build arguments>...]",
        names.join("|")
    );
    let command = args.next();
    let program = args.next();
    let mut prepared = false;
    let selected = match (command.as_deref().and_then(|s| s.to_str()), program) {
        (Some("review-docs"), None) => return review::run(root),
        (Some("test-block"), None) => return test_block(root),
        (Some("codegen"), None) => names,
        (Some(cmd @ ("codegen" | "inc-build")), Some(name)) => {
            let Some(name) = names.iter().find(|s| name == s.as_str()) else {
                return Err(format!("unknown program {name:?}. {usage}").into());
            };
            if cmd == "inc-build" {
                return incremental::build(root, name, args);
            }
            prepared = match args.next() {
                None => false,
                Some(flag) if flag == "--generated-vspark" => true,
                _ => return Err(usage.into()),
            };
            if args.next().is_some() {
                return Err(usage.into());
            }
            vec![name.clone()]
        }
        (Some("--help" | "-h"), None) => {
            println!("{usage}");
            return Ok(());
        }
        _ => return Err(usage.into()),
    };
    let _lock = codegen_lock(root)?;
    for name in selected {
        run(root, &name, prepared)?;
    }
    Ok(())
}

fn codegen_lock(root: &Path) -> io::Result<File> {
    let local = root.join(".local");
    fs::create_dir_all(&local)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(local.join("witness-codegen.lock"))?;
    lock.lock()?;
    Ok(lock)
}

// Advice adapters use module_path!(), so the generated crates need the
// library target's real name even when the program uses a dependency alias.
fn component_libraries(root: &Path, manifest: &Path) -> io::Result<String> {
    #[derive(serde::Deserialize)]
    struct Graph {
        packages: Vec<Package>,
    }
    #[derive(serde::Deserialize)]
    struct Package {
        manifest_path: std::path::PathBuf,
        name: String,
        targets: Vec<Target>,
    }
    #[derive(serde::Deserialize)]
    struct Target {
        name: String,
        kind: Vec<String>,
    }
    let metadata = Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()?;
    if !metadata.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&metadata.stderr).into_owned(),
        ));
    }
    let graph: Graph = serde_json::from_slice(&metadata.stdout)?;
    let mut libraries = String::new();
    let base = root.join("component-libraries");
    for package in graph.packages {
        let Ok(relative) = package.manifest_path.strip_prefix(&base) else {
            continue;
        };
        let Some(lib) = package
            .targets
            .iter()
            .find(|t| t.kind.iter().any(|k| k == "lib" || k == "rlib"))
        else {
            continue;
        };
        let dir = relative.parent().unwrap();
        let path = format!("../../component-libraries/{}", dir.display());
        libraries.push_str(&format!(
            "{} = {{ package = {:?}, path = {path:?}, default-features = false }}\n",
            lib.name, package.name
        ));
    }
    Ok(libraries)
}

fn run(root: &Path, name: &str, prepared: bool) -> io::Result<()> {
    if prepared && !snapshot::uses_prepared_package(root, name)? {
        return Err(io::Error::other(format!(
            "{name} does not declare a prepared key dependency"
        )));
    }
    let mut runner = snapshot::stage(root, name, "wgc");
    runner.write("Cargo.lock", snapshot::lock_template(root, name, "wgc")?)?;
    let manifest = runner.dir.join("Cargo.toml");
    let mut key_features = vec!["rcs/generated-vspark", "rcs/prover"];
    // EVM key preparation validates the Mul256 component. Keep BitZ out
    // of ordinary generation and of the other program families.
    if snapshot::lock_family(name) == "evm_block" {
        key_features.push("rcs/bitz");
    }
    let contents = format!(
        r#"[package]
name = "zoltraak-wgc-{name}"
version = "0.1.0"
edition = "2024"
publish = false

[[bin]]
name = "zoltraak-wgc-{name}"
path = "../../xtask/src/codegen.rs"

[features]
generated-vspark = {key_features:?}

[dependencies]
rcs = {{ path = "../..", default-features = false }}
program = {{ package = "{name}-program", path = "../../examples/{name}/program" }}
"#
    );
    runner.write("Cargo.toml", contents)?;
    runner.finish()?;
    let libraries = component_libraries(root, &manifest)?;
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--locked", "--quiet", "--manifest-path"])
        .arg(manifest)
        .arg("--target-dir")
        .arg(
            env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| root.join("target").into_os_string()),
        )
        .args(
            prepared
                .then_some(["--features", "generated-vspark"])
                .into_iter()
                .flatten(),
        )
        .arg("--")
        .arg(name)
        .arg(libraries)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "code generation failed for {name}"
        )));
    }
    Ok(())
}

// Keep the prover, application and generated witness crates in release mode.
// Optimizing the integration test itself can take longer than the entire build.
fn test_block(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let example = root.join("examples/evm_block");
    let target = env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| root.join("target").into());
    let build = Command::new(env!("CARGO"))
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target)
        .args(["rustc", "--locked", "--release", "--manifest-path"])
        .arg(example.join("Cargo.toml"))
        .args([
            "--features",
            "proof,generated-vspark",
            "--test",
            "block",
            "--message-format=json-render-diagnostics",
            "--",
            "-C",
            "opt-level=0",
            "-C",
            "lto=off",
        ])
        .stderr(std::process::Stdio::inherit())
        .output()?;
    if !build.status.success() {
        return Err("could not build the EVM block tests".into());
    }
    // Cargo reports the exact executable even when it reuses a cached build.
    let source = example.join("tests/block.rs");
    let messages = serde_json::Deserializer::from_slice(&build.stdout);
    for message in messages.into_iter::<serde_json::Value>() {
        let msg = message?;
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["src_path"].as_str().map(Path::new) == Some(source.as_path())
            && let Some(binary) = msg["executable"].as_str()
        {
            let status = Command::new(binary)
                .current_dir(&example)
                .arg("--test-threads=1")
                .status()?;
            if !status.success() {
                return Err(format!("EVM block tests failed ({status})").into());
            }
            return Ok(());
        }
    }
    Err("Cargo did not report the EVM block test executable".into())
}

#[test]
fn generated_libraries_follow_dependencies_and_crate_names() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let program = root.join("examples/renamed/program");
    let library = root.join("component-libraries/memory");
    for dir in [&program, &library] {
        fs::create_dir_all(dir.join("src"))?;
        fs::write(dir.join("src/lib.rs"), "")?;
    }
    fs::write(
        library.join("Cargo.toml"),
        r#"[package]
name = "vm-memory"
version = "0.1.0"
[lib]
name = "cells"
"#,
    )?;
    let manifest = program.join("Cargo.toml");
    fs::write(
        &manifest,
        r#"[package]
name = "renamed"
version = "0.1.0"
[dependencies]
alias = { package = "vm-memory", path = "../../../component-libraries/memory" }
"#,
    )?;
    let lock = program.join("Cargo.lock");
    assert!(component_libraries(&root, &manifest).is_err());
    assert!(!lock.exists(), "metadata must not generate a lockfile");
    fs::write(
        lock,
        r#"version = 4
[[package]]
name = "renamed"
version = "0.1.0"
dependencies = ["vm-memory"]
[[package]]
name = "vm-memory"
version = "0.1.0"
"#,
    )?;
    let libraries = component_libraries(&root, &manifest)?;
    assert_eq!(
        libraries,
        "cells = { package = \"vm-memory\", path = \"../../component-libraries/memory\", default-features = false }\n"
    );
    Ok(())
}

#[test]
fn discovers_only_program_manifests_in_name_order() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let examples = root.join("examples");
    for path in ["z-example/program", "common", "a_example/program"] {
        let dir = examples.join(path);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("Cargo.toml"), "")?;
    }
    fs::create_dir_all(examples.join("unfinished/program"))?;
    assert_eq!(programs(root)?, ["a_example", "z-example"]);
    Ok(())
}
