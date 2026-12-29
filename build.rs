// SPDX-License-Identifier: MIT OR Apache-2.0
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "metal")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64")
    {
        let driver = "src/verifier/prover/chi/metal/driver.m";
        println!("cargo:rerun-if-changed={driver}");
        cc::Build::new()
            .file(driver)
            .flag("-fobjc-arc")
            .compile("zoltraak_metal");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=Metal");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=objc");
    }
}
