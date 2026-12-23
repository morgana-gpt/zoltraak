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

fn run(root: &Path, name: &str) -> io::Result<()> {
    let runner = root.join(".local").join(format!("{name}-wgc"));
    fs::create_dir_all(&runner)?;
    let manifest = runner.join("Cargo.toml");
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
    if fs::read_to_string(&manifest).ok().as_ref() != Some(&contents) {
        fs::write(&manifest, contents)?;
    }
    // Seed the runner with the repository's pinned dependency versions.
    let lock = runner.join("Cargo.lock");
    if !lock.exists() {
        fs::copy(root.join("Cargo.lock"), lock)?;
    }
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--quiet", "--manifest-path"])
        .arg(manifest)
        .arg("--target-dir")
        .arg(
            env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| root.join("target").into_os_string()),
        )
        .arg("--")
        .arg(name)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "code generation failed for {name}"
        )));
    }
    Ok(())
}

#[test]
fn discovers_only_program_manifests_in_name_order() -> io::Result<()> {
    let root = env::temp_dir().join(format!("zoltraak-discovery-{}", std::process::id()));
    fs::create_dir(&root)?;
    let examples = root.join("examples");
    for path in ["z-example/program", "common", "a_example/program"] {
        let dir = examples.join(path);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("Cargo.toml"), "")?;
    }
    fs::create_dir_all(examples.join("unfinished/program"))?;
    let names = programs(&root);
    fs::remove_dir_all(root)?;
    assert_eq!(names?, ["a_example", "z-example"]);
    Ok(())
}
