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
    assert!(!generated.contains("::unused::invoke_native("));
    assert!(generated.contains("use program::Target;"));
    assert!(generated.contains("<Target as Program>::State"));
    assert!(generated.contains("<Target as Program>::Config"));
    assert!(generated.contains("Target::inputs().as_ref()"));
    assert!(!generated.contains("ProgramConfig"));
    assert!(!generated.contains("ProgramState"));
    assert!(generated.contains("Scheduler::run_generated(PLANS"));
    assert!(!generated.contains("dispatcher.load_static("));
    assert!(!generated.contains("FrameAddress"));
    assert!(!generated.contains("state.dispatcher.inputs(id)["));
    assert!(generated.contains("::invoke_native"));
    assert!(generated.contains("dispatcher.store_advice::<"));
    assert!(generated.contains("dispatcher.output_static("));
    assert!(generated.contains("dispatcher.for_advice()"));
    assert!(!generated.contains("dispatcher.advice("));
    assert!(!generated.contains("frame.slots"));
    let ping_pong =
        fs::read_to_string(repo.join(".local/ping_pong-wg1-witness/src/lib.rs")).unwrap();
    assert!(!ping_pong.contains("continue_here()"));
    assert!(!ping_pong.contains("scratch"));
    assert!(!ping_pong.contains("publish(&[1])"));
    let plans: Vec<_> = ping_pong
        .lines()
        .filter(|line| line.starts_with("Plan{"))
        .collect();
    assert_eq!(plans.len(), 3);
    assert_eq!(ping_pong.matches("::publish::invoke_native(").count(), 3);
    assert_eq!(
        ping_pong.matches("::publish_seed::invoke_native(").count(),
        1
    );
    assert_eq!(ping_pong.matches("::packet::resolve(").count(), 1);
    assert_eq!(ping_pong.matches("fn tasklet_").count(), 8);
    assert_eq!(ping_pong.matches("match tasklet").count(), 1);
    assert!(!ping_pong.contains("match group"));
    assert!(!ping_pong.contains("match component"));
    assert!(ping_pong.contains("let arg_1: u64 = (frame.words::<"));
    assert_eq!(ping_pong.matches(",arg_0,arg_1,arg_2,[]);").count(), 3);
    for (plan, id) in plans.iter().zip([0, 2, 5]) {
        assert!(plan.contains(&format!("entry:{id},")));
    }
    for worker in [2, 5] {
        let start = format!("fn tasklet_{worker}(");
        let entry = ping_pong
            .split_once(&start)
            .unwrap()
            .1
            .split_once("\n}\n")
            .unwrap()
            .0;
        assert_eq!(entry.matches("dispatcher.frame_static::<").count(), 1);
        assert_eq!(entry.matches("dispatcher.port_base(id)").count(), 1);
    }
    assert_eq!(ping_pong.matches("::subscribe::invoke_native(").count(), 4);
    assert!(!ping_pong.contains("dispatcher.read_words::<"));
    assert!(ping_pong.contains("ports.destination::<64>"));
    assert_eq!(
        ping_pong
            .matches("let ports = state.dispatcher.port_base(id)")
            .count(),
        3
    );
    assert!(ping_pong.contains("output_from_frame::<"));
    assert!(!ping_pong.contains("permutation"));
    assert!(!ping_pong.contains("TupleSite"));
    assert!(!ping_pong.contains("invoke_image"));
    assert!(
        plans[1..]
            .iter()
            .all(|line| line.contains("advice_words:2,"))
    );
    // One key per packet. Reads in both stages use the program's resolver.
    assert!(ping_pong.contains("::packet::resolve(state.state, frame.words::<"));
    let writer = fs::read_to_string(repo.join(".local/ping_pong-wg2-witness/src/lib.rs")).unwrap();
    assert_eq!(writer.matches("::packet::resolve(state,").count(), 4);
    assert!(plans[0].contains("groups:2,"));
    // The default N=2 exchange has entry plus two receive-dependent groups
    // in each worker, including A's final output publication.
    assert!(plans[1..].iter().all(|line| line.contains("groups:3,")));
    let shift = fs::read_to_string(repo.join(".local/left_shift-wg1-witness/src/lib.rs")).unwrap();
    assert!(shift.contains("pure_0(inputs)"));
    assert!(shift.contains("::helpers::shift::lshift::invoke_native("));
    assert!(!shift.contains("::helpers::shift::mask::invoke_native("));
    assert!(!shift.contains("::zoltraak_witness_runtime::E"));
    assert!(!generated.contains("impl Spawn"));
    assert!(!generated.contains("pub struct Execution"));
    assert!(generated.contains("fn tasklet_0(state:&mut Execution"));
    assert!(!generated.contains("impl_spawn!"));
    assert!(!generated.contains("__Wg1State_"));
    assert!(!generated.contains("trait State"));
    assert!(!generated.contains("wg1::Target"));
    assert!(!generated.contains("type ComponentId ="));
    assert_eq!(
        generated
            .matches("::program::call::visit::invoke_native::<16,_>(")
            .count(),
        3
    );
    assert_eq!(generated.matches("::pair::invoke_native::<16>(").count(), 1);
    // Both calls share their pure prerequisite in the same entry tasklet.
    assert_eq!(generated.matches("::double::invoke_native(").count(), 1);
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

#[test]
fn loop_context_and_exit_use_their_own_signatures() {
    use std::{fs, path::Path, process::Command};
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = repo.join("target/loop-witness");
    let src = fixture.join("src");
    fs::create_dir_all(src.join("bin")).unwrap();
    fs::write(
        fixture.join("Cargo.toml"),
        r#"[package]
name = "loop-witness"
version = "0.1.0"
edition = "2024"
[features]
extract = []
prover = ["rcs/prover"]
[dependencies]
evm = { path = "../../component-libraries/evm" }
rcs = { path = "../..", default-features = false }
zoltraak-witness-runtime = { path = "../../witness-runtime" }
serde_json = "1"
"#,
    )
    .unwrap();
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
        let output = Command::new(env!("CARGO"))
            .current_dir(&fixture)
            .env("CARGO_TARGET_DIR", repo.join("target"))
            .args([
                "run",
                "--offline",
                "--quiet",
                "--bin",
                bin,
                "--features",
                features,
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
