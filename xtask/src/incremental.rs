//! Incremental release builds with linker-managed ThinLTO.
use std::{env, ffi::OsString, fs, io, path::Path, process::Command};

pub const CACHE_ENV: &str = "ZOLTRAAK_THINLTO_CACHE";

fn options(mut args: impl Iterator<Item = OsString>) -> io::Result<(bool, Vec<OsString>)> {
    let mut regenerate = false;
    for arg in args.by_ref() {
        if arg == "--" {
            break;
        }
        if arg != "--regenerate" || regenerate {
            return Err(io::Error::other(format!(
                "unexpected argument {arg:?}, pass Cargo arguments after --"
            )));
        }
        regenerate = true;
    }
    Ok((regenerate, args.collect()))
}

fn generated(root: &Path, name: &str) -> bool {
    root.join("examples")
        .join(name)
        .join("Cargo.lock")
        .is_file()
        && [
            "affine-kernels",
            "matrices",
            "vspark",
            "wg1-witness",
            "wg2-witness",
        ]
        .iter()
        .all(|kind| {
            let dir = root.join(".local").join(format!("{name}-{kind}"));
            fs::read_to_string(dir.join(".generated-files")).is_ok_and(|files| {
                dir.join("Cargo.toml").is_file()
                    && dir.join("src/lib.rs").is_file()
                    && files.lines().all(|file| dir.join(file).is_file())
            })
        })
}

fn prepared_requested(args: &[OsString]) -> bool {
    let mut iter = args.iter().filter_map(|s| s.to_str());
    while let Some(arg) = iter.next() {
        if arg == "--all-features" {
            return true;
        }
        let list = match arg {
            "--features" | "-F" => iter.next(),
            _ => arg
                .strip_prefix("--features=")
                .or_else(|| arg.strip_prefix("-F")),
        };
        if list.is_some_and(|s| s.split([',', ' ']).any(|f| f == "generated-vspark")) {
            return true;
        }
    }
    false
}

pub fn build(
    root: &Path,
    name: &str,
    args: impl Iterator<Item = OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (regenerate, forwarded) = options(args)?;
    if !cfg!(target_os = "linux") {
        return Err("inc-build currently requires Linux with the bundled LLD linker".into());
    }
    {
        let _lock = super::codegen_lock(root)?;
        let prepared =
            prepared_requested(&forwarded) && super::snapshot::uses_prepared_package(root, name)?;
        let missing_key = prepared
            && !root
                .join(".local")
                .join(format!("{name}-vspark/prover.key"))
                .is_file();
        if regenerate || missing_key || !generated(root, name) {
            super::run(root, name, prepared)?;
        }
    }
    let target =
        env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |p| root.join(p));
    let cache = target.join("thinlto-cache");
    fs::create_dir_all(&cache)?;
    // Only the workspace binary needs the wrapper. Cargo already emits
    // linker-plugin bitcode for the dependencies of a ThinLTO build.
    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["build", "--release", "--locked", "--manifest-path"])
        .arg(root.join("examples").join(name).join("Cargo.toml"))
        .args(forwarded)
        .env("CARGO_TARGET_DIR", target)
        .env_remove("CARGO_INCREMENTAL")
        .env("CARGO_PROFILE_RELEASE_INCREMENTAL", "true")
        .env("CARGO_PROFILE_RELEASE_LTO", "thin")
        .env("RUSTC_WORKSPACE_WRAPPER", env::current_exe()?)
        .env(CACHE_ENV, cache)
        .status()?;
    if !status.success() {
        return Err(format!("incremental build failed for {name} ({status})").into());
    }
    Ok(())
}

fn plugin_args(args: &mut Vec<OsString>, cache: OsString) {
    if !args
        .windows(2)
        .any(|w| w[0] == "--crate-type" && w[1] == "bin")
    {
        return;
    }
    let Some(flag) = args
        .windows(2)
        .position(|w| w[0] == "-C" && w[1] == "lto=thin")
    else {
        return;
    };
    args[flag + 1] = "linker-plugin-lto".into();
    let mut option = OsString::from("-Clink-arg=-Wl,--lto-O3,--thinlto-cache-dir=");
    option.push(cache);
    args.push(option);
}

pub fn rustc(cache: OsString) -> io::Result<()> {
    let mut command = env::args_os().skip(1);
    let compiler = command
        .next()
        .ok_or_else(|| io::Error::other("missing rustc path"))?;
    let mut args = command.collect();
    plugin_args(&mut args, cache);
    let mut compiler = Command::new(compiler);
    compiler.args(args).env_remove(CACHE_ENV);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(compiler.exec())
    }
    #[cfg(not(unix))]
    Err(io::Error::other("inc-build requires Linux"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_feature_forwarding() {
        for args in [
            vec!["--features", "timings,generated-vspark"],
            vec!["--features=generated-vspark"],
            vec!["-Fgenerated-vspark"],
            vec!["--all-features"],
        ] {
            assert!(prepared_requested(
                &args.into_iter().map(OsString::from).collect::<Vec<_>>()
            ));
        }
        assert!(!prepared_requested(&["--features=timings".into()]));
    }

    #[test]
    fn forward_only_after_separator() {
        let parse = |args: &[&str]| options(args.iter().map(OsString::from));
        assert_eq!(parse(&[]).unwrap(), (false, vec![]));
        assert_eq!(
            parse(&["--regenerate", "--", "--timings"]).unwrap(),
            (true, vec![OsString::from("--timings")])
        );
        let cargo = ["--features", "a,b", "--example", "root"];
        assert_eq!(
            parse(&["--", "--features", "a,b", "--example", "root"]).unwrap(),
            (false, cargo.map(OsString::from).to_vec())
        );
        assert!(parse(&["--timings"]).is_err());
    }

    #[test]
    fn only_change_thin_lto_binaries() {
        for (kind, mode) in [("lib", "lto=thin"), ("bin", "lto=fat"), ("bin", "lto=thin")] {
            let original =
                ["--crate-type", kind, "-C", mode, "-C", "codegen-units=1"].map(OsString::from);
            let mut args = original.to_vec();
            plugin_args(&mut args, "cache dir".into());
            if kind == "bin" && mode == "lto=thin" {
                assert_eq!(args[3], "linker-plugin-lto");
                assert_eq!(args[5], "codegen-units=1");
                assert_eq!(
                    args[6],
                    "-Clink-arg=-Wl,--lto-O3,--thinlto-cache-dir=cache dir"
                );
            } else {
                assert_eq!(args, original);
            }
        }
    }

    #[test]
    fn detect_incomplete_generated_package_trees() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        assert!(!generated(root, "example"));
        for kind in [
            "affine-kernels",
            "matrices",
            "vspark",
            "wg1-witness",
            "wg2-witness",
        ] {
            let dir = root.join(".local").join(format!("example-{kind}"));
            fs::create_dir_all(dir.join("child/src"))?;
            fs::create_dir_all(dir.join("src"))?;
            let files = "Cargo.toml\nsrc/lib.rs\nchild/Cargo.toml\nchild/src/lib.rs";
            for path in files.lines() {
                fs::write(dir.join(path), "")?;
            }
            fs::write(dir.join(".generated-files"), files)?;
        }
        assert!(!generated(root, "example"));
        fs::create_dir_all(root.join("examples/example"))?;
        fs::write(root.join("examples/example/Cargo.lock"), "")?;
        assert!(generated(root, "example"));
        fs::remove_file(root.join(".local/example-wg2-witness/child/src/lib.rs"))?;
        assert!(!generated(root, "example"));
        Ok(())
    }
}
