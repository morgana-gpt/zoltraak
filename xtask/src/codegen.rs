mod packages;
mod snapshot;
use rcs::dsl::build::Program;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process,
};

const KERNEL_MANIFEST: &str = r#"[package]
name = "affine-kernels"
version = "0.1.0"
edition = "2024"
publish = false

[features]
extract = ["dep:serde_json"]

[[bin]]
name = "wgc"
path = "src/main.rs"
required-features = ["extract"]

[dependencies]
serde_json = { version = "1", optional = true }
rcs = { path = "../..", default-features = false }
@libraries@program = { package = "@name@-program", path = "../../examples/@name@/program" }
"#;

const WGC: &str = r#"
fn main() {
    let terms=affine_kernels::extract().unwrap_or_else(|e|panic!("{e}"));
    let path = std::env::args_os().nth(1).unwrap();
    if std::fs::read(&path).ok().as_ref() != Some(&terms) {
        std::fs::write(path, terms).unwrap();
    }
}
"#;

const WITNESS_MANIFEST: &str = r#"[package]
name = "zoltraak-wg1-witness"
version = "0.1.0"
edition = "2024"
publish = false
license = "MIT OR Apache-2.0"

[dependencies]
affine-kernels = { path = "../affine-kernels" }
zoltraak-witness-runtime = { path = "../../witness-runtime", features = ["field"] }
rcs = { path = "../..", default-features = false }
@libraries@program = { package = "@name@-program", path = "../../examples/@name@/program" }
"#;

// WG1 owns the freshness check. Let Cargo track the native kernels and their
// transitive dependencies as build inputs, including changes inside helpers.
const MATRIX_DEPS: &str = r#"
[build-dependencies]
affine-kernels = { path = "../affine-kernels", features = ["extract"] }
"#;

const CHECK_MATRICES: &str = r#"
fn main() {
    println!("cargo::rerun-if-changed=terms.json");
    let command = "cargo xtask codegen @name@";
    let current = affine_kernels::extract()
        .unwrap_or_else(|e| panic!("affine extraction failed, run `{command}` after correcting the helper\n{e}"));
    let expected = std::fs::read("terms.json")
        .unwrap_or_else(|e| panic!("cannot read generated affine terms, run `{command}`\n{e}"));
    assert!(current == expected, "stale generated matrices, run `{command}`");
}
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let name = args.next().expect("xtask supplies the program name");
    let libraries = args.next().expect("xtask supplies component dependencies");
    codegen::<program::Target>(&name, &libraries)
}

fn codegen<P: Program>(name: &str, libraries: &str) -> Result<(), Box<dyn std::error::Error>> {
    let built = P::build();
    let runner = Path::new(env!("CARGO_MANIFEST_DIR"));
    let local = runner.parent().unwrap();
    let root = local.parent().unwrap();

    let prefix = format!("{name}-");
    let specialize = |template: &str| {
        template
            .replace("@name@", name)
            .replace("@libraries@", libraries)
            .replace("../affine-kernels", &format!("../{prefix}affine-kernels"))
    };
    let witness_manifest = specialize(WITNESS_MANIFEST);
    let generator = witness_manifest.clone() + &specialize(MATRIX_DEPS);
    let kernel_path = format!("../{prefix}affine-kernels");
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    // Compile the candidate kernels before publishing them. A rejected helper
    // must leave the previous kernels and matrices paired.
    let mut packages = packages::Packages::default();
    let mut kernels = snapshot::stage(root, name, "affine-kernels");
    kernels.write("src/main.rs", WGC)?;
    let kernel_manifest = packages.emit(
        name,
        "affine-kernels",
        &mut kernels,
        specialize(KERNEL_MANIFEST),
        built.emit_kernel_crates(),
        libraries,
    )?;
    let candidate = kernels.dir.file_name().unwrap().to_str().unwrap();
    let terms = kernels.dir.join("terms.json");
    let status = process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["run", "--locked", "--quiet", "--manifest-path"])
        .arg(kernels.dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .args(["--features", "extract", "--bin", "wgc", "--"])
        .arg(&terms)
        .status()?;
    if !status.success() {
        return Err("affine kernel compilation or extraction failed".into());
    }
    let terms = fs::read(terms)?;
    built.install_extraction(&terms)?;
    let example = root.join("examples").join(name);
    let template = fs::read_to_string(example.join("Cargo.lock.in"))?;
    let mut data = Vec::new();
    for kind in ["matrices", "vspark"] {
        let mut project = snapshot::stage(root, name, kind);
        if kind == "vspark" && snapshot::uses_prepared_package(root, name)? {
            let manifest = packages::manifest("zoltraak-prepared") + "\n[features]\nprover = []\n";
            project.write("Cargo.toml", &manifest)?;
            #[cfg(feature = "generated-vspark")]
            {
                let start = std::time::Instant::now();
                let (verify, prove) = rcs::Protocol::prepare_vspark(&built, Default::default())?;
                eprintln!(
                    "V-SPARK preparation {:?}, verifier {} bytes, prover extension {} bytes",
                    start.elapsed(),
                    verify.len(),
                    prove.len()
                );
                project.write("verifier.key", verify)?;
                project.write("prover.key", prove)?;
                project.write(
                    "src/lib.rs",
                    r#"pub static VERIFIER: &[u8] = include_bytes!("../verifier.key");
#[cfg(feature = "prover")]
pub static PROVER: &[u8] = include_bytes!("../prover.key");
"#,
                )?;
            }
            #[cfg(not(feature = "generated-vspark"))]
            project.write(
                "src/lib.rs",
                format!(
                    "compile_error!(\"run cargo xtask codegen {name} --generated-vspark first\");\n"
                ),
            )?;
            project.finish()?;
            data.push((kind, project, manifest));
            continue;
        }
        let package = format!("zoltraak-{kind}");
        let mut manifest = packages::manifest(&package);
        manifest.push_str("rcs = { path = \"../..\", default-features = false }\n");
        let units = if kind == "matrices" {
            built.emit_matrices_crates()
        } else {
            built.emit_vspark_crates()
        };
        let manifest = packages.emit(name, &package, &mut project, manifest, units, libraries)?;
        check(root, &project.dir, &target, kind)?;
        data.push((kind, project, manifest));
    }
    let mut draft = snapshot::stage(root, name, "wg1-witness");
    draft.write("terms.json", terms)?;
    draft.write("build.rs", specialize(CHECK_MATRICES))?;
    let staged = format!("../{candidate}");
    let generator = packages.emit(
        name,
        "zoltraak-wg1-witness",
        &mut draft,
        generator.replace(&kernel_path, &staged),
        built.emit_wg1_crates::<P::Config>(),
        libraries,
    )?;
    check(root, &draft.dir, &target, "WG1")?;

    let mut wg2 = snapshot::stage(root, name, "wg2-witness");
    let manifest = witness_manifest.replace("zoltraak-wg1-witness", "zoltraak-wg2-witness");
    let manifest = packages.emit(
        name,
        "zoltraak-wg2-witness",
        &mut wg2,
        manifest.replace(&kernel_path, &staged),
        built.emit_wg2_crates(),
        libraries,
    )?;
    check(root, &wg2.dir, &target, "WG2")?;

    let lock = packages.expand(
        &template,
        &[
            "affine-kernels",
            "zoltraak-wg1-witness",
            "zoltraak-wg2-witness",
            "zoltraak-matrices",
            "zoltraak-vspark",
        ],
    );
    for (kind, project, manifest) in data {
        project.publish(local.join(format!("{prefix}{kind}")), &manifest)?;
    }
    kernels.publish(
        local.join(format!("{prefix}affine-kernels")),
        &kernel_manifest,
    )?;
    draft.publish(
        local.join(format!("{prefix}wg1-witness")),
        &generator.replace(&staged, &kernel_path),
    )?;
    wg2.publish(
        local.join(format!("{prefix}wg2-witness")),
        &manifest.replace(&staged, &kernel_path),
    )?;
    snapshot::update(&example.join("Cargo.lock"), lock.as_bytes())?;
    println!("Generated {name} packages in .local/");
    Ok(())
}

fn check(root: &Path, draft: &Path, target: &Path, name: &str) -> io::Result<()> {
    let status = process::Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["check", "--locked", "--quiet", "--lib", "--manifest-path"])
        .arg(draft.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!("{name} validation failed")));
    }
    Ok(())
}
