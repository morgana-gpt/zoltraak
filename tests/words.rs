//! Mixed-width tuples are generated only in WG2.
use rcs::dsl::build::*;
use std::{fs, path::Path, process::Command};
struct Cfg<const W: usize>;
impl<const W: usize> Config for Cfg<W> {
    type Metadata = ();
    const WORD_BITS: usize = W;
    const COMPONENT_ID_BITS: usize = 64;
    const FIELD_BITS: usize = 128;
}

#[component(unconstr_inputs = [16, 80])]
fn narrow(b: &mut Builder<Cfg<32>>) {
    let inputs = std::array::from_fn::<_, 2, _>(|i| b.to_wtns(b.unconstr_input(i)));
    let mut fields = vec![b.constant(8, &[42]), b.constant(56, &[0])];
    fields.extend(b.normalize_words(&inputs).into_iter().map(|x| x.untyped()));
    b.left(&fields);
}
#[component(unconstr_inputs = [65, 129])]
fn wide(b: &mut Builder<Cfg<128>>) {
    let inputs = std::array::from_fn::<_, 2, _>(|i| b.to_wtns(b.unconstr_input(i)));
    let mut fields = vec![b.constant(64, &[42])];
    fields.extend(b.normalize_words(&inputs).into_iter().map(|x| x.untyped()));
    b.left(&fields);
}

#[test]
fn generated_images_pack_32_and_128_bit_words_without_a_payload_array() {
    let narrow = component_registry!(narrow)
        .target(narrow::ID)
        .build(&Cfg::<32>)
        .unwrap();
    let wide = component_registry!(wide)
        .target(wide::ID)
        .build(&Cfg::<128>)
        .unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (bits, program, code, inputs, expected) in [
        (
            32,
            &narrow,
            narrow.emit_wg1::<Cfg<32>>(),
            "[0xbeef,0x0123456789abcdef,0xaabb]",
            "[42,0x89abcdef0000beef,0x0000aabb01234567]",
        ),
        (
            128,
            &wide,
            wide.emit_wg1::<Cfg<128>>(),
            "[0xabcdef,1,0xfedcba9876543210,0x0011223344556677,1]",
            "[42,0xabcdef,1,0xfedcba9876543210,0x0011223344556677,1,0]",
        ),
    ] {
        assert!(code.contains(&format!("WORD_BITS == {bits},")));
        assert!(!code.contains("ReadWord"));
        assert!(!code.contains("read_frame("));
        assert!(!code.contains("permutation"));
        let dir = root.join(format!("target/word-boundary-{bits}"));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/generated.rs"), code).unwrap();
        fs::write(dir.join("src/writer.rs"), program.emit_wg2()).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                r#"
[package]
name="word-boundary-{bits}"
version="0.0.0"
edition="2024"
[dependencies]
rcs={{path="../..",default-features=false}}
zoltraak-witness-runtime={{path="../../witness-runtime"}}
"#
            ),
        )
        .unwrap();
        fs::write(dir.join("src/main.rs"), format!(r#"
extern crate self as program;
extern crate self as words;
use rcs::dsl::build::*;
mod generated;
mod writer;
pub struct Cfg;
impl Config for Cfg {{
 type Metadata=();const WORD_BITS:usize={bits};const COMPONENT_ID_BITS:usize=64;const FIELD_BITS:usize=128;
}}
#[derive(Default)]pub struct State;
pub struct Target;
impl Program for Target {{
 type Config=Cfg;type State=State;type Inputs=[u64;{input_words}];
 fn build()->BuiltProgram{{unreachable!()}}
 fn inputs()->Self::Inputs{{{inputs}}}
}}
fn main(){{
 let (records,result)=generated::generate();
 assert!(result.is_empty());
 let w = writer::write(writer::allocate(&records, 1, &writer::BalancedStaticScheduler));
 assert_eq!(w.permutation_instance(0,0,0),&{expected});
 assert!(records[0].advice().is_empty());
}}
"#, input_words=if bits==32 {3}else{5})).unwrap();
        let output = Command::new(env!("CARGO"))
            .current_dir(&dir)
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env("CARGO_NET_OFFLINE", "true")
            .args(["run", "--quiet"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{bits}-bit fixture: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
