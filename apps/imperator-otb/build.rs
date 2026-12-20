//! Removes the need for `DirectML.dll` on Windows, see `apps/imperator/build.rs`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let is = |name: &str, value| std::env::var(name).as_deref() == Ok(value);
    if is("CARGO_CFG_TARGET_OS", "windows") && is("CARGO_CFG_TARGET_ENV", "msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:DirectML.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}
