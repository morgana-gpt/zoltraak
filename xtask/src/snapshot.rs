//! Reconcile only files owned by the generator. The launcher serializes runs.
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Component, Path, PathBuf},
};

const MANIFEST: &str = ".generated-files";

fn check_path(dir: &Path, path: &str) -> io::Result<()> {
    if path.is_empty()
        || path == MANIFEST
        || path.contains(['\n', '\r'])
        || !Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid generated path {path:?}"),
        ));
    }
    let mut current = dir.to_owned();
    for part in Path::new(path) {
        current.push(part);
        if current.is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "symlink in generated path",
            ));
        }
    }
    Ok(())
}

// Never truncate a file another Cargo invocation may already have opened.
pub fn update(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::read(path) {
        Ok(old) if old == bytes => return Ok(()),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".wgc-write-{}", std::process::id()));
    use std::io::Write;
    let mut file = fs::File::create_new(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

// Stream large generated sources to disk and retain just the complete file list.
pub struct Snapshot {
    pub dir: PathBuf,
    files: BTreeSet<String>,
}

impl Snapshot {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            files: BTreeSet::new(),
        }
    }

    pub fn write(&mut self, path: &str, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        check_path(&self.dir, path)?;
        update(&self.dir.join(path), bytes.as_ref())?;
        self.files.insert(path.to_owned());
        Ok(())
    }

    pub fn finish(&self) -> io::Result<()> {
        let manifest = self.dir.join(MANIFEST);
        let old = match fs::read_to_string(&manifest) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        for name in old.lines() {
            check_path(&self.dir, name)?;
            if !self.files.contains(name) {
                match fs::remove_file(self.dir.join(name)) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    other => other?,
                }
            }
        }
        let list = self
            .files
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        update(&manifest, list.as_bytes())
    }

    // Only the affine dependency path changes when publishing witness crates.
    #[allow(dead_code)] // Only the standalone codegen driver publishes snapshots.
    pub fn publish(&self, dir: PathBuf, manifest: &str) -> io::Result<()> {
        let mut dst = Self::new(dir);
        for path in &self.files {
            if path == "Cargo.toml" {
                dst.write(path, manifest)?;
            } else if path.ends_with("/Cargo.toml") {
                let contents = fs::read_to_string(self.dir.join(path))?;
                dst.write(path, contents.replace("../../.stage-", "../../"))?;
            } else {
                dst.write(path, fs::read(self.dir.join(path))?)?;
            }
        }
        dst.finish()
    }
}

pub fn stage(root: &Path, name: &str, kind: &str) -> Snapshot {
    Snapshot::new(root.join(".local").join(format!(".stage-{name}-{kind}")))
}

// The template lists each generated root package, including optional paths
// that Cargo resolves even when the application feature is disabled.
pub fn uses_prepared_package(root: &Path, name: &str) -> io::Result<bool> {
    Ok(
        fs::read_to_string(root.join("examples").join(name).join("Cargo.lock.in"))?
            .lines()
            .any(|line| line == r#"name = "zoltraak-prepared""#),
    )
}

pub fn lock_family(name: &str) -> &'static str {
    match name {
        "evm" => "evm_block",
        n if n.starts_with("evm_") => "evm_block",
        "recursion" => "recursion",
        _ => "ram",
    }
}

pub fn lock_template(root: &Path, name: &str, kind: &str) -> io::Result<String> {
    if matches!(kind, "matrices" | "vspark") {
        return Ok(fs::read_to_string(root.join("xtask/locks/data.lock"))?
            .replace("zoltraak-data", &format!("zoltraak-{kind}")));
    }
    let template = lock_family(name);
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
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_files_keep_timestamps_and_only_stale_outputs_disappear() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let stage = temp.path().join("stage");
        let published = temp.path().join("published");
        let emit = |extra: bool| -> io::Result<Snapshot> {
            let mut s = Snapshot::new(stage.clone());
            s.write("Cargo.toml", "candidate")?;
            s.write("src/lib.rs", "same")?;
            if extra {
                s.write("src/old.rs", "removed component")?;
            }
            s.finish()?;
            Ok(s)
        };
        emit(true)?.publish(published.clone(), "published")?;
        let stamp = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100);
        for dir in [&stage, &published] {
            fs::File::options()
                .write(true)
                .open(dir.join("src/lib.rs"))?
                .set_modified(stamp)?;
            fs::write(dir.join("src/user.rs"), "unmanaged")?;
        }
        let next = emit(false)?;
        assert!(!stage.join("src/old.rs").exists());
        assert!(published.join("src/old.rs").exists());
        next.publish(published.clone(), "published")?;
        for dir in [&stage, &published] {
            assert_eq!(fs::metadata(dir.join("src/lib.rs"))?.modified()?, stamp);
            assert_eq!(fs::read_to_string(dir.join("src/user.rs"))?, "unmanaged");
            assert!(!dir.join("src/old.rs").exists());
        }
        assert_eq!(fs::read_to_string(stage.join("Cargo.toml"))?, "candidate");
        assert_eq!(
            fs::read_to_string(published.join("Cargo.toml"))?,
            "published"
        );
        Ok(())
    }

    #[test]
    fn manifest_cannot_delete_outside_snapshot() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("stage");
        fs::create_dir(&dir)?;
        fs::write(temp.path().join("keep"), "saved")?;
        fs::write(dir.join(MANIFEST), "../keep")?;
        assert!(Snapshot::new(dir).finish().is_err());
        assert!(temp.path().join("keep").exists());
        Ok(())
    }
}
