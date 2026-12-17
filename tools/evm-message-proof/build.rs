fn main() {
    for name in [
        "PROFILE",
        "OPT_LEVEL",
        "DEBUG",
        "TARGET",
        "CARGO_CFG_TARGET_FEATURE",
        "CARGO_ENCODED_RUSTFLAGS",
    ] {
        println!(
            "cargo:rustc-env=EVM_PROOF_{name}={}",
            std::env::var(name).unwrap_or_default()
        );
    }
}
