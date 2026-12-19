//! Links the runtime library of clang on macOS.
//!
//! The ONNX Runtime binaries check the version of macOS with a function of
//! this library, and the Rust linker command does not include it.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let output = Command::new("clang")
        .arg("--print-runtime-dir")
        .output()
        .expect("clang comes with the command line tools of Xcode");
    let folder = String::from_utf8(output.stdout).expect("the path is UTF-8");
    println!("cargo:rustc-link-search=native={}", folder.trim());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
