//! Local path packages vary with the selected registry. Preserve every pinned
//! non-generated package in the template, including versions and checksums.
use crate::snapshot::Snapshot;
use rcs::dsl::build::GeneratedCrates;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    io,
};

#[derive(Default)]
pub struct Packages {
    // The edges added to an existing top-level package and the children they name.
    edges: BTreeMap<String, BTreeSet<String>>,
}

pub fn manifest(package: &str) -> String {
    format!(
        "[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\n"
    )
}

impl Packages {
    pub fn emit(
        &mut self,
        name: &str,
        package: &str,
        project: &mut Snapshot,
        mut parent: String,
        crates: GeneratedCrates,
        libraries: &str,
    ) -> io::Result<String> {
        // Cargo can reuse a path dependency at the same relative path in
        // another generated workspace. The same helper can have different
        // specializations in each program. Keep its Rust import name stable.
        let package_name = |unit: &str| format!("{unit}-{name}");
        let mut children = String::new();
        for (unit, body) in crates.children {
            let mut deps = BTreeSet::new();
            let child = package_name(&unit);
            let mut cargo = manifest(&child);
            if package.contains("witness") {
                deps.insert("zoltraak-witness-runtime".to_owned());
                cargo.push_str("zoltraak-witness-runtime = { path = \"../../../witness-runtime\", features = [\"field\"] }\n");
            }
            if !package.contains("witness")
                || body.libraries.contains("rcs")
                || body.libraries.contains("program")
            {
                deps.insert("rcs".to_owned());
                cargo.push_str("rcs = { path = \"../../..\", default-features = false }\n");
            }
            for library in body.libraries {
                match library.as_str() {
                    "program" => {
                        deps.insert(format!("{name}-program"));
                        writeln!(cargo,"program = {{ package = \"{name}-program\", path = \"../../../examples/{name}/program\" }}").unwrap();
                    }
                    "zoltraak_witness_runtime" | "rcs" => {}
                    _ => {
                        let line = libraries
                            .lines()
                            .find(|l| l.starts_with(&format!("{library} = ")))
                            .ok_or_else(|| {
                                io::Error::other(format!("unknown component library {library}"))
                            })?;
                        deps.insert(line.split('"').nth(1).unwrap().to_owned());
                        writeln!(
                            cargo,
                            "{}",
                            line.replace(
                                "../../component-libraries",
                                "../../../component-libraries"
                            )
                        )
                        .unwrap();
                    }
                }
            }
            for kernel in body.kernels {
                let dependency = package_name(&kernel);
                writeln!(
                    cargo,
                    "{kernel} = {{ package = {dependency:?}, path = \"../../.stage-{name}-affine-kernels/{kernel}\" }}"
                )
                .unwrap();
                deps.insert(dependency);
            }
            project.write(&format!("{unit}/Cargo.toml"), cargo)?;
            project.write(
                &format!("{unit}/src/lib.rs"),
                format!("#![allow(non_snake_case)]\n{}", body.source),
            )?;
            self.edges
                .entry(package.into())
                .or_default()
                .insert(child.clone());
            writeln!(
                children,
                "{unit} = {{ package = {child:?}, path = {unit:?} }}"
            )
            .unwrap();
            assert!(
                self.edges.insert(child, deps).is_none(),
                "duplicate generated package"
            );
        }
        parent.insert_str(
            parent.find("[dependencies]\n").unwrap() + "[dependencies]\n".len(),
            &children,
        );
        project.write("src/lib.rs", crates.parent)?;
        project.write("Cargo.toml", &parent)?;
        let root = project.dir.parent().unwrap().parent().unwrap();
        let kind = package.strip_prefix("zoltraak-").unwrap_or(package);
        let lock = crate::snapshot::lock_template(root, name, kind)?;
        project.write("Cargo.lock", self.expand(&lock, &[package]))?;
        project.finish()?;
        Ok(parent)
    }

    pub fn expand(&self, template: &str, roots: &[&str]) -> String {
        let mut lock = String::new();
        let mut children = BTreeSet::new();
        for section in template.split_inclusive("[[package]]\n") {
            let name = section
                .strip_prefix("name = \"")
                .and_then(|p| p.split_once('"'))
                .map(|(s, _)| s);
            let Some(names) = name
                .filter(|n| roots.contains(n) || *n == "affine-kernels")
                .and_then(|n| self.edges.get(n))
            else {
                lock.push_str(section);
                continue;
            };
            let (start, rest) = section.split_once("dependencies = [\n").unwrap();
            writeln!(lock, "{start}dependencies = [").unwrap();
            for child in names {
                writeln!(lock, " {child:?},").unwrap();
                children.insert(child);
            }
            lock.push_str(rest);
        }
        let kernel_deps = children
            .iter()
            .flat_map(|c| self.edges[*c].iter())
            .filter(|k| k.starts_with("kernel_"))
            .collect::<Vec<_>>();
        children.extend(kernel_deps);
        while let Some(child) = children.pop_first() {
            writeln!(
                lock,
                "\n[[package]]\nname = {child:?}\nversion = \"0.1.0\"\ndependencies = ["
            )
            .unwrap();
            for dep in &self.edges[child] {
                writeln!(lock, " {dep:?},").unwrap();
            }
            lock.push_str("]\n");
        }
        lock
    }
}
