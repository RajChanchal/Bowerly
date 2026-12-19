fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_clang_runtime();
    }
    tauri_build::build()
}

/// llama.cpp's Metal code uses `@available`, which compiles to calls to
/// `__isPlatformVersionAtLeast`. Recent Rust releases provide that symbol from std,
/// where release LTO can drop it, so the app fails to link. Clang's own runtime
/// (`libclang_rt.osx.a`) always has it; the linker only takes what is missing.
fn link_clang_runtime() {
    let Ok(out) = std::process::Command::new("xcrun")
        .args(["clang", "--print-runtime-dir"])
        .output()
    else {
        println!("cargo:warning=xcrun not found: not linking clang's runtime");
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || dir.is_empty() {
        println!("cargo:warning=could not find clang's runtime directory");
        return;
    }
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
