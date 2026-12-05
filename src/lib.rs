//! lib.rs (v1.3)
//! Usagi: rapid 2D game prototyping with Lua.
//!
//! Crate root for the library target. The module tree and compatibility
//! facade moved here from main.rs (v2.0 is now a thin bin shell) so the same
//! code builds as an Android cdylib (`libusagi.so`, loaded by NativeActivity)
//! while desktop keeps the bin + CLI.
//!
//! Target map:
//! - Desktop: `usagi::cli::run()` owns parsing, fused-bundle detection, and
//!   every subcommand. Compiled and unchanged.
//! - Web (target_os = "emscripten"): the JS shell fetches a `.usagi` bundle
//!   and writes it to `/game.usagi` in the wasm virtual FS before `main()`
//!   runs; `cli::run()`'s emscripten branch executes that bundle. The CLI is
//!   compiled but every subcommand is gated off.
//! - Android (target_os = "android"): NativeActivity loads the cdylib and
//!   raylib's `native_app_glue` defines `android_main`, which calls the C
//!   `main` symbol. The `#[no_mangle] extern "C" fn main` below is that
//!   symbol, and `ANativeActivity_onCreate` is re-exported through a
//!   `#[no_mangle]` forwarder because the cdylib version script hides
//!   static-archive symbols from the framework's dlsym. It routes logs to logcat, reads `game.usagi` straight out of
//!   the APK's `assets/` via the AAssetManager (pointers come from the glue
//!   accessors raylib-sys appends to `rcore_android.c`), captures the app's
//!   private data path for the persistence layer, and then runs the exact
//!   same session loop as desktop. There is no CLI on Android: an APK has no
//!   terminal and no developer filesystem, so `cli/` is not compiled at all.

mod core;
mod features;
mod session;

// The CLI compiles wherever a terminal can exist: desktop and web (where
// only the bundle entry survives). Android has neither a terminal nor a
// filesystem layout the CLI tools understand. `pub` because the desktop bin
// (src/main.rs) calls `usagi::cli::run()` across the crate boundary.
#[cfg(not(target_os = "android"))]
pub mod cli;

pub use core::api;
pub use core::assets;
pub use core::assets::font;
pub use core::config;
pub use core::diag;
pub use core::draw_context;
pub use core::effect;
pub use core::error;
pub use core::error::{Error, Result};
pub use core::input;
pub use core::msg;
pub use core::palette;
pub use core::persistence;
pub use core::persistence::{game_id, keymap, pad_map, project_name, save, settings};
pub use core::pixels;
pub use core::platform::icon;
pub use core::platform::render;
pub use core::preprocess;
pub use core::recolor;
pub use core::shader;
pub use core::vfs;
pub use core::vfs::bundle;

#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use cli::init;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use cli::loveify;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use cli::{export, font_bake, macos_app, refresh, templates, update};

#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use features::capture;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use features::launcher;
pub use features::menu_items;
pub use features::pause;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub use features::tools;

/// NativeActivity entry point.
///
/// raylib's Android platform layer (`rcore_android.c` + the NDK's
/// `android_native_app_glue.c`) defines `android_main` itself and calls the
/// C `main` symbol with `argc = 1, argv = ["usagi"]` on the glue thread — the
/// same thread that owns the EGL context. This `main` is that symbol.
///
/// The Activity entry itself is exported via `ANativeActivity_onCreate`
/// below: rustc's cdylib version script (`global: #[no_mangle] symbols;
/// local: *;`) hides every symbol linked in from static archives, and lld —
/// the NDK's only linker since r23 — gives version-script patterns
/// precedence over `--export-dynamic-symbol`. So raylib-sys (build.rs v1.2)
/// compiles the NDK glue under `-DANativeActivity_onCreate=
/// __sola_anative_activity_on_create`, and the forwarder below re-exports
/// the renamed symbol under the literal name the framework `dlsym`s. The
/// same trick android-activity uses for its own glue.
///
/// Blocking here is correct: native_app_glue's `android_main` calls `main`
/// synchronously and the Activity stays alive for as long as this call
/// stack runs. The session loop drives frames via `EndDrawing`, whose
/// Android `PollInputEvents` drains the native_app_glue looper; on
/// APP_CMD_DESTROY `WindowShouldClose` turns true and the loop exits, the
/// `Session` drops its GPU resources while the context is still alive,
/// `CloseWindow` finishes the Activity, and `main` returns — letting
/// `android_main` wrap up.
///
/// The return value is ignored by `android_main` (`(void)main(...)`); it
/// only feeds logcat for debugging.
///
/// v1.3: before anything else, panics route to logcat AND
/// `<data>/error.txt` (stderr is invisible on Android, so an unwired panic
/// aborts with nothing on screen and nothing in `adb logcat -s usagi`), and
/// any `run_android` error is persisted to `<data>/error.txt` — see
/// `core/platform/android.rs` — plus rendered on screen for ~12 s so a
/// phone-only user sees the actual reason. A native fault (SIGSEGV etc.)
/// bypasses Rust entirely; `install_signal_logger` (v1.3) covers that layer
/// from inside `run_android`.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn main(_argc: i32, _argv: *mut *mut std::ffi::c_char) -> i32 {
    // First breadcrumb, before anything that can fail: if this line is NOT
    // in `adb logcat -s usagi`, the process died before `main` — i.e. the
    // cdylib never finished loading (dlopen/linker failure), and the crash
    // is in load-time symbol resolution, not engine code. If it IS there,
    // every later crash is attributable to a boot stage.
    crate::msg::info!(
        "boot: usagi {} android, lua backend = {}",
        env!("CARGO_PKG_VERSION"),
        crate::core::lua::backend_name()
    );
    crate::core::platform::android::install_panic_hook();
    match session::run_android() {
        Ok(()) => 0,
        Err(e) => {
            crate::msg::err!("boot failed: {e}");
            let text = format!("boot failed: {e}");
            crate::core::platform::android::write_boot_error(&text);
            // The phone-only answer: show the reason on the screen. Swallows
            // its own errors — if the window can't come up this is a no-op.
            crate::core::platform::android::show_boot_error_screen(&text);
            1
        }
    }
}

// Renamed NativeActivity entry point inside the static raylib.
//
// Defined by the NDK's `android_native_app_glue.c` as compiled by
// raylib-sys's build script (v1.3), which passes
// `-DANativeActivity_onCreate=__sola_anative_activity_on_create`. The
// arguments are `ANativeActivity*`, `void* savedState`, and
// `size_t savedStateSize` — all forwarded opaquely; this crate never
// touches the NDK struct layouts (see `core/platform/android.rs`).
#[cfg(target_os = "android")]
unsafe extern "C" {
    fn __sola_anative_activity_on_create(
        activity: *mut std::ffi::c_void,
        saved_state: *mut std::ffi::c_void,
        saved_state_size: usize,
    );
}

// The symbol Android's framework `dlsym`s after `System.loadLibrary`.
// Rust-defined (`#[no_mangle]`), so it survives the cdylib version script,
// and its reference into the renamed glue pulls the glue object out of
// `libraylib.a` — no linker flags required.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn ANativeActivity_onCreate(
    activity: *mut std::ffi::c_void,
    saved_state: *mut std::ffi::c_void,
    saved_state_size: usize,
) {
    // SAFETY: the framework passes a valid ANativeActivity and may pass a
    // null savedState; the glue handles both. Signature matches the NDK's
    // `ANativeActivity_onCreate(ANativeActivity*, void*, size_t)`.
    unsafe {
        __sola_anative_activity_on_create(activity, saved_state, saved_state_size);
    }
}
