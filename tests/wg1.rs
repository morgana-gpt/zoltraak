//! Compile and execute the actual generated WG1 in a downstream binary.

#[test]
fn discovery() {
    use std::{fs, path::Path, process::Command};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO"))
            .current_dir(repo)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args(args)
            .output()
            .unwrap();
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
    assert!(generated.contains("impl Dispatch<State> for Dispatcher"));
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
            .matches("::program::call::visit::invoke::<4,_>(")
            .count(),
        3
    );
    assert_eq!(generated.matches("::pair::invoke::<4>(").count(), 1);
    assert_eq!(generated.matches("::double::invoke(").count(), 1);
    let kernels = fs::read_to_string(repo.join(".local/affine-kernels/src/lib.rs")).unwrap();
    assert!(generated.contains("::affine_kernels::kernel_"));
    assert_eq!(kernels.matches("::wg1::reorder::native(").count(), 1);
    assert_eq!(kernels.matches("::split::native::<7,6>").count(), 1);
    assert!(kernels.contains("::shift_down::native::<7>"));
    for name in ["wg1", "ram", "left_shift"] {
        run(&[
            "test",
            "--locked",
            "--quiet",
            "--manifest-path",
            &format!("examples/{name}/Cargo.toml"),
        ]);
    }
}
