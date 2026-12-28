//! Discover programs without linking them into xtask. Cargo compiles the same
//! driver against just the selected program and its transitive dependencies.
mod review;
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let names = programs(root)?;
    let mut args = env::args().skip(1);
    let usage = format!(
        "Usage: cargo xtask review-docs\n       cargo xtask codegen [{}]",
        names.join("|")
    );
    let selected = match (args.next().as_deref(), args.next(), args.next()) {
        (Some("review-docs"), None, None) => return review::run(root),
        (Some("codegen"), None, None) => names,
        (Some("codegen"), Some(name), None) if names.contains(&name) => vec![name],
        (Some("codegen"), Some(name), None) => {
            return Err(format!("unknown program {name:?}. {usage}").into());
        }
        (Some("--help" | "-h"), None, None) => {
            println!("{usage}");
            return Ok(());
        }
        _ => return Err(usage.into()),
    };

    let local = root.join(".local");
    fs::create_dir_all(&local)?;
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(local.join("witness-codegen.lock"))?;
    lock.lock()?;
    for name in selected {
        run(root, &name)?;
    }
    Ok(())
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

// Each stage is a standalone Cargo project. Programs with the same dependency
// graph share a complete lockfile. Only the two local package names vary.
fn stage(root: &Path, name: &str, kind: &str) -> io::Result<tempfile::TempDir> {
    let template = match name {
        "evm" => "evm_block",
        n if n.starts_with("evm_") => "evm_block",
        "recursion" => "recursion",
        _ => "ram",
    };
    let source = root
        .join("xtask/locks")
        .join(template)
        .join(format!("{kind}.lock"));
    let lock = fs::read_to_string(source)?
        .replace(
            &format!("\"{template}-program\""),
            &format!("\"{name}-program\""),
        )
        .replace(
            &format!("\"zoltraak-wgc-{template}\""),
            &format!("\"zoltraak-wgc-{name}\""),
        );
    let dir = tempfile::Builder::new()
        .prefix("witness-codegen-")
        .tempdir_in(root.join(".local"))?;
    fs::write(dir.path().join("Cargo.lock"), lock)?;
    Ok(dir)
}

fn run(root: &Path, name: &str) -> io::Result<()> {
    let runner = stage(root, name, "wgc")?;
    let manifest = runner.path().join("Cargo.toml");
    let contents = format!(
        r#"[package]
name = "zoltraak-wgc-{name}"
version = "0.1.0"
edition = "2024"
publish = false

[[bin]]
name = "zoltraak-wgc-{name}"
path = "../../xtask/src/codegen.rs"

[dependencies]
rcs = {{ path = "../..", default-features = false }}
program = {{ package = "{name}-program", path = "../../examples/{name}/program" }}
"#
    );
    fs::write(&manifest, contents)?;
    let libraries = component_libraries(root, &manifest)?;
    let kernels = stage(root, name, "affine-kernels")?;
    let wg1 = stage(root, name, "wg1-witness")?;
    let wg2 = stage(root, name, "wg2-witness")?;
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--locked", "--quiet", "--manifest-path"])
        .arg(manifest)
        .arg("--target-dir")
        .arg(
            env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| root.join("target").into_os_string()),
        )
        .arg("--")
        .arg(name)
        .arg(libraries)
        .arg(kernels.path().file_name().unwrap())
        .arg(wg1.path().file_name().unwrap())
        .arg(wg2.path().file_name().unwrap())
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "code generation failed for {name}"
        )));
    }
    Ok(())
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
