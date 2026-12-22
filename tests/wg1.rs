//! Compile and execute the actual generated WG1 in a downstream binary.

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
    run(&["xtask", "codegen"]);
    let generated = fs::read_to_string(repo.join(".local/wg1-witness/src/lib.rs")).unwrap();
    assert!(!generated.contains("::unused::invoke("));
    assert!(generated.contains("use program::Target;"));
    assert!(generated.contains("<Target as Program>::State"));
    assert!(generated.contains("<Target as Program>::Config"));
    assert!(generated.contains("Target::inputs().as_ref()"));
    assert!(!generated.contains("ProgramConfig"));
    assert!(!generated.contains("ProgramState"));
    assert!(generated.contains("Scheduler::run_generated(PLANS"));
    assert!(generated.contains("dispatcher.load_static("));
    assert!(generated.contains("dispatcher.record_static("));
    assert!(generated.contains("dispatcher.output_static("));
    assert!(generated.contains("dispatcher.for_advice()"));
    assert!(!generated.contains("dispatcher.advice("));
    assert!(!generated.contains("frame.slots"));
    let exchange =
        fs::read_to_string(repo.join(".local/ping_pong-wg1-witness/src/lib.rs")).unwrap();
    assert!(exchange.contains("continue_here()"));
    assert!(!exchange.contains("scratch"));
    assert!(exchange.contains("dispatcher.port(id,"));
    assert!(!exchange.contains("publish(&[1])"));
    let shift = fs::read_to_string(repo.join(".local/left_shift-wg1-witness/src/lib.rs")).unwrap();
    assert!(shift.contains("pure_0(inputs,"));
    assert!(shift.contains("::helpers::shift::lshift::invoke("));
    assert!(!shift.contains("::helpers::shift::mask::invoke("));
    assert!(!shift.contains("::zoltraak_witness_runtime::E"));
    assert!(!generated.contains("impl Spawn"));
    assert!(!generated.contains("pub struct Execution"));
    assert!(generated.contains("fn visit_0(state:&mut Execution"));
    assert!(!generated.contains("impl_spawn!"));
    assert!(!generated.contains("__Wg1State_"));
    assert!(!generated.contains("trait State"));
    assert!(!generated.contains("wg1::Target"));
    assert!(!generated.contains("type ComponentId ="));
    assert_eq!(
        generated
            .matches("::program::call::visit::invoke::<16,_>(")
            .count(),
        3
    );
    assert_eq!(generated.matches("::pair::invoke::<16>(").count(), 1);
    // The two calls consume the same pure prerequisite in different tasklets.
    assert_eq!(generated.matches("::double::invoke(").count(), 2);
    let kernels = fs::read_to_string(repo.join(".local/affine-kernels/src/lib.rs")).unwrap();
    assert!(generated.contains("::affine_kernels::kernel_"));
    assert_eq!(kernels.matches("::wg1::reorder::native(").count(), 1);
    assert_eq!(kernels.matches("::split::native::<128,64,64>").count(), 1);
    assert!(kernels.contains("::shift_down::native::<128>"));
    for name in ["wg1", "ram", "left_shift", "ping_pong", "arithmetic"] {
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
        fs::create_dir_all(dst.join("src")).unwrap();
        let manifest = fs::read_to_string(src.join("Cargo.toml")).unwrap();
        fs::write(
            dst.join("Cargo.toml"),
            manifest.replace("\"../..", "\"../../.."),
        )
        .unwrap();
        for file in ["Cargo.lock", "build.rs", "terms.json"] {
            if src.join(file).exists() {
                fs::copy(src.join(file), dst.join(file)).unwrap();
            }
        }
        for file in fs::read_dir(src.join("src")).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), dst.join("src").join(file.file_name())).unwrap();
        }
    }
    let check = [
        "check",
        "--locked",
        "--manifest-path",
        "target/wg1-freshness/left_shift-wg1-witness/Cargo.toml",
    ];
    run(&check);
    let kernel = fixture.join("left_shift-affine-kernels/src/lib.rs");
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
