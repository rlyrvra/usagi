//! main.rs (v2.0)
//! Usagi: rapid 2D game prototyping with Lua.
//!
//! Thin binary shell. The module tree and compatibility facade live in
//! `lib.rs` so the same code also builds as an Android cdylib; the
//! bin delegates to `usagi::cli::run()`, which owns CLI parsing,
//! fused-bundle detection, and the web entry.
//!
//! On Android the bin target is never used — NativeActivity loads
//! `libusagi.so` (the cdylib), whose exported `main` symbol is the entry
//! point (see lib.rs). The stub arm below only exists so `cargo build`
//! without `--lib` still compiles for the Android target.

fn main() -> std::process::ExitCode {
    #[cfg(not(target_os = "android"))]
    {
        usagi::cli::run()
    }
    #[cfg(target_os = "android")]
    {
        // The Android entry is the cdylib's exported `main` (lib.rs v1.0),
        // not this bin. NativeActivity never spawns this binary.
        std::process::ExitCode::SUCCESS
    }
}
