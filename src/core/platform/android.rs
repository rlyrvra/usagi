//! core/platform/android.rs (v1.5)
//!
//! The Android runtime bridge. NativeActivity gives the engine three things
//! it cannot reach from plain Rust: the app-private data directory, the APK
//! asset manager, and a visible log sink. This module wraps all three.
//!
//! How the pointers arrive without mirroring NDK struct layouts: raylib-sys's
//! build script (v1.3) appends two tiny C accessors to the vendored
//! `rcore_android.c` — `sola_android_asset_manager()` returns the
//! `AAssetManager*` from `android_app->activity`, and
//! `sola_android_data_path()` returns `internalDataPath` (the app's private,
//! always-writable storage root, e.g. `/data/user/0/<pkg>/files`). They are
//! valid from the moment `android_main` runs, which is before our exported
//! `main` executes, so no synchronization is needed. C does the field access
//! because `struct android_app` / `ANativeActivity` layouts shift between NDK
//! releases; Rust only ever sees opaque pointers and a C string.
//!
//! The data path is captured once into a `OnceLock` and shared process-wide:
//! `core/persistence/save.rs` (v4.0) keys every save/settings/keymap/
//! pad-map write off it. That is the Android replacement for
//! `directories::ProjectDirs`, which has no Android backend and would return
//! an error for every write.
//!
//! APK asset reads go through `libandroid.so`'s AAssetManager API, declared
//! here as externs. `libandroid` and `liblog` are linked by raylib-sys's
//! build script for Android, so no new Cargo dependency is required. The
//! game bundle (`assets/game.usagi`) is read straight into memory — no
//! extraction to disk — and handed to `Bundle::deserialize`.
//!
//! Logging: stdout/stderr are invisible on Android (no console). Every
//! `msg::*` macro routes through `__android_log_write` with an `INFO` /
//! `WARN` / `ERROR` priority under the `usagi` tag, visible via
//! `adb logcat -s usagi`.
//!
//! Diagnostics (v1.3 — three layers, so a failed boot always answers
//! "why" without adb):
//!
//! 1. Panics: `install_panic_hook` routes the panic message to logcat
//!    AND `<data>/error.txt` (v1.2 only had logcat, which needs a PC),
//!    then defers to the hook that was installed before it, keeping
//!    abort semantics (the release profile builds with `panic = "abort"`)
//!    untouched.
//! 2. Native faults (SIGSEGV/SIGBUS/SIGILL/SIGFPE/SIGABRT — raylib/EGL/
//!    driver code panics never reach the Rust hook):
//!    `install_signal_logger` pre-opens `<data>/error.txt` and a
//!    signal-handler writes the signal number straight into it with
//!    async-signal-safe `write(2)`, then restores the default disposition
//!    and re-raises so the system's own tombstone flow still runs. No
//!    allocation, no locks, no unwinding inside the handler.
//! 3. Boot errors the engine survives: `show_boot_error_screen` renders
//!    the message with raylib's default font for ~12 s (or until the
//!    user closes the app), so a phone-only user sees the actual reason
//!    on screen. `run_android` errors and the boot log are also kept in
//!    `<data>/error.txt` — read with
//!    `adb shell cat /data/data/<pkg>/files/error.txt`
//!    (`<pkg>` is `com.usagi.<game-slug>`); a successful launch deletes it.
//!
//! v1.4 adds two window/lifecycle bridges backed by the same glue block:
//!
//! - `set_immersive(true)` hides the status/navigation bars at boot
//!    (wave-2 A4). The glue's JNI call uses `systemUiVisibility`, which
//!    every supported API (28–35) honors, and the glue re-applies it on
//!    every `APP_CMD_RESUME` so the bars don't reappear after a task
//!    switch.
//! - The glue silences the master audio volume on `APP_CMD_PAUSE` and
//!    restores it on `APP_CMD_RESUME` (wave-2 D0): raylib's android
//!    backend does nothing on PAUSE (upstream leaves `break;`), and the
//!    engine's Rust loop is parked inside the glue's event poll while the
//!    app is backgrounded — the miniaudio thread would otherwise keep
//!    playing music with no Rust code running to pause it. The engine
//!    never touches the master volume (it mixes per-stream), so 0/1 is
//!    lossless.
//!
//! v1.5 fixes the boot regression this bridge caused: the immersive
//! extern was a hard import, and a build against a glue older than the
//! engine (the vendored file still carrying a v1.3 block satisfied the
//! old marker guard, and the `[patch.crates-io]` git URL pins exactly
//! that old fork) produced a cdylib whose `dlopen` died on Android's
//! load-time symbol resolution — "app has stopped", zero logs, before
//! any of the diagnostics below could run. Two layers make that class of
//! bug impossible:
//!
//! 1. The engine's own `build.rs` (v1.0) compiles a **weak** C fallback
//!    definition of `sola_android_set_immersive` into libusagi.so. When
//!    the glue defines the symbol strongly (current fork) the linker
//!    binds the extern to the glue's JNI implementation — immersive
//!    works; when the glue predates the bridge the extern binds to the
//!    weak no-op, which logs a logcat warning and returns — bars stay
//!    visible. Either way the import resolves at LINK time, so a stale
//!    glue can never produce a cdylib that fails to load.
//! 2. The CI bionic audit (android.yml) plus the export's template guard
//!    (`require_system_only_needed`) flag any non-bionic UND import or
//!    template cdylib before a device ever sees it.

use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

/// Log priorities for `__android_log_write`. Mirrors
/// `android/log.h`'s `ANDROID_LOG_*` values (INFO=4, WARN=5, ERROR=6).
const ANDROID_LOG_INFO: i32 = 4;
const ANDROID_LOG_WARN: i32 = 5;
const ANDROID_LOG_ERROR: i32 = 6;

/// Tag every engine line with `usagi` so `adb logcat -s usagi` shows the
/// whole engine + game conversation.
const LOG_TAG: &str = "usagi";

unsafe extern "C" {
    /// Appended to the vendored `rcore_android.c` by raylib-sys build.rs v1.2
    /// (marker `sola-android-glue`). Returns `app->activity->assetManager`
    /// or null before `android_main` has run (never the case on our call
    /// path).
    fn sola_android_asset_manager() -> *mut std::ffi::c_void;

    /// Same glue block. Returns `app->activity->internalDataPath` — the
    /// app's private internal storage root — or null.
    fn sola_android_data_path() -> *const std::ffi::c_char;

    /// Wave-2 A4 (glue v1.4+): hides/shows the status and navigation bars
    /// through `View.setSystemUiVisibility` (IMMERSIVE_STICKY). Resolved at
    /// LINK time, never a runtime failure: the engine's `build.rs` links a
    /// weak no-op fallback carrying the same name (v1.5), so a glue older
    /// than the bridge binds to the fallback — which logs a logcat warning
    /// and leaves the bars visible — instead of staying unresolved (the
    /// load-time crash this module once shipped). The glue itself swallows
    /// JNI failures, so a missing framework method also degrades to "bars
    /// stay visible".
    fn sola_android_set_immersive(on: i32);

    /// libandroid.so. Opaque AAssetManager / AAsset handles; `mode` is an
    /// `AAssetMode` (we use STREAMING = 2, a sequential full read).
    fn AAssetManager_open(
        mgr: *mut std::ffi::c_void,
        filename: *const std::ffi::c_char,
        mode: i32,
    ) -> *mut std::ffi::c_void;
    fn AAsset_read(asset: *mut std::ffi::c_void, buf: *mut u8, count: usize) -> i32;
    fn AAsset_getLength64(asset: *mut std::ffi::c_void) -> i64;
    fn AAsset_close(asset: *mut std::ffi::c_void);

    /// liblog.so. Non-variadic sibling of `__android_log_print`; takes the
    /// already-formatted line.
    fn __android_log_write(
        prio: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}

/// AAssetMode::STREAMING — a sequential read with a small buffer. Works for
/// any APK asset (stored or deflated) and never needs the whole file mapped.
const AASSET_MODE_STREAMING: i32 = 2;

/// The app-private data root, captured on first use from the glue accessor.
/// Lives for the rest of the process; the persistence layer reads it from
/// every call site without threading a parameter through the session.
static DATA_PATH: OnceLock<PathBuf> = OnceLock::new();

/// The raw fd of the pre-opened `<data>/error.txt` used by the signal
/// handler (v1.3). `-1` until `install_signal_logger` runs. A plain number
/// because `write(2)` inside a signal handler may touch nothing else.
static SIGNAL_FD: AtomicI32 = AtomicI32::new(-1);

/// Captures the NativeActivity data path into the process-wide slot.
///
/// Called once from `session::run_android` before any persistence call can
/// run. Errors are surfaced, not swallowed: a missing data path means every
/// save write would silently fail, so failing fast at boot with a logcat
/// line is the honest behavior.
pub fn install_data_path() -> Result<&'static Path, String> {
    let ptr = unsafe { sola_android_data_path() };
    if ptr.is_null() {
        return Err(
            "android: internal data path unavailable (glue accessor returned null; \
             is the sola-android-glue block present in rcore_android.c?)"
                .into(),
        );
    }
    let s = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    if s.is_empty() {
        return Err("android: internal data path is empty".into());
    }
    let path = PathBuf::from(s);
    if DATA_PATH.set(path).is_err() {
        // set() failing means a previous install already ran; that value is
        // just as good, so treat it as success.
    }
    Ok(data_path().expect("just installed above"))
}

/// The captured app-private data root, or `None` before installation.
/// The persistence layer treats `None` as an IO error rather than guessing
/// a writable directory.
pub fn data_path() -> Option<&'static Path> {
    // `Path::as_path` as a fn pointer is the unstable `str_as_str` shape;
    // the closure keeps the deref explicit and stable.
    DATA_PATH.get().map(|p| p.as_path())
}

/// Hides (`on = true`) or restores (`false`) the status/navigation bars.
///
/// Best-effort by contract on both layers: the glue swallows JNI failures
/// ("bars stay visible"), and the engine's weak fallback (build.rs v1.0)
/// covers a glue that predates the bridge — the extern binds to the
/// fallback, which logs a one-line logcat warning, and the call returns.
/// See the module header (v1.5) for why the fallback exists: it is what
/// turned the wave-2 load-time crash into a graceful degradation.
pub fn set_immersive(on: bool) {
    unsafe { sola_android_set_immersive(if on { 1 } else { 0 }) };
}

/// Reads `name` out of the APK's `assets/`. Errors name the asset so a
/// mispackaged APK (missing `assets/game.usagi`) points straight at the fix.
pub fn load_apk_asset(name: &str) -> std::io::Result<Vec<u8>> {
    let mgr = unsafe { sola_android_asset_manager() };
    if mgr.is_null() {
        return Err(std::io::Error::other(
            "android: asset manager unavailable (glue accessor returned null)",
        ));
    }
    let cname = CString::new(name)
        .map_err(|_| std::io::Error::other(format!("android: asset name contained NUL: {name}")))?;
    let asset = unsafe { AAssetManager_open(mgr, cname.as_ptr(), AASSET_MODE_STREAMING) };
    if asset.is_null() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("android: APK asset not found: {name}"),
        ));
    }
    let len = unsafe { AAsset_getLength64(asset) };
    let mut out: Vec<u8> = if len > 0 {
        Vec::with_capacity(len as usize)
    } else {
        Vec::new()
    };
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let n = unsafe { AAsset_read(asset, chunk.as_mut_ptr(), chunk.len()) };
        if n < 0 {
            unsafe { AAsset_close(asset) };
            return Err(std::io::Error::other(format!(
                "android: read failed: {name}"
            )));
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n as usize]);
    }
    unsafe { AAsset_close(asset) };
    Ok(out)
}

/// One logcat line under the `usagi` tag. Non-fatal failures are silent —
/// logging must never take the app down.
pub fn log_line(priority: i32, text: &str) {
    let Ok(tag) = CString::new(LOG_TAG) else {
        return;
    };
    // Strip NULs that would truncate the C string mid-line.
    let Ok(body) = CString::new(text.replace('\0', "\\0")) else {
        return;
    };
    unsafe { __android_log_write(priority, tag.as_ptr(), body.as_ptr()) };
}

/// `msg::info!` sink. See `msg.rs` (v3.0) for the routing.
pub fn info_line(text: &str) {
    log_line(ANDROID_LOG_INFO, text);
}

/// `msg::warn!` sink.
pub fn warn_line(text: &str) {
    log_line(ANDROID_LOG_WARN, text);
}

/// `msg::err!` sink.
pub fn error_line(text: &str) {
    log_line(ANDROID_LOG_ERROR, text);
}

/// Routes panics to logcat and `<data>/error.txt` before the default hook
/// (and its abort) run.
///
/// A panic on Android otherwise prints to stderr, which nothing shows: the
/// process aborts and the launcher reports a bare crash. The hook logs the
/// panic message + location under the `usagi` tag first (v1.2), and since
/// v1.3 also persists it to error.txt — logcat needs a PC attached at the
/// right moment, while the file just needs the user to know it exists —
/// then defers to the hook that was installed before it, keeping abort
/// semantics untouched. Called once from the exported `main` before any
/// engine work.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let text = format!("panic: {info}");
        error_line(&text);
        write_boot_error(&text);
        previous(info);
    }));
}

/// Persists a boot failure next to the save data so it survives past the
/// crash. Best-effort by design: a read-only data path must not mask the
/// real error, which is already on logcat by the time this runs.
pub fn write_boot_error(text: &str) {
    if let Some(root) = data_path() {
        let _ = std::fs::write(root.join("error.txt"), text);
    }
}

/// Removes a stale `error.txt` once a session actually boots. Without this
/// a successful launch leaves the previous failure on disk forever.
pub fn clear_boot_error() {
    if let Some(root) = data_path() {
        let _ = std::fs::remove_file(root.join("error.txt"));
        SIGNAL_FD.store(-1, Ordering::Relaxed);
    }
}

// ---- v1.4: native-fault logging (signal layer) ----------------------------

/// Linux open(2) flag values (identical on bionic) for the pre-opened fd.
/// O_APPEND keeps a later signal write from clobbering a message the panic
/// hook already put in the file (the SIGABRT that follows a panic lands in
/// this handler too).
const O_WRONLY: i32 = 1;
const O_CREAT: i32 = 0o100;
const O_TRUNC: i32 = 0o1000;
const O_APPEND: i32 = 0o2000;

unsafe extern "C" {
    /// libc. Only the async-signal-safe subset is called from the handler:
    /// `write` and `raise`. `open`/`sigaction` run during installation only.
    fn open(path: *const std::ffi::c_char, flags: i32, ...) -> i32;
    fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
    fn raise(sig: i32) -> i32;
}

/// Signals worth recording. Matches <signal.h> on every Linux/bionic arch.
fn signal_name(sig: i32) -> &'static str {
    match sig {
        4 => "SIGILL (illegal instruction)",
        6 => "SIGABRT (abort — a Rust panic aborts here after the panic hook wrote its message)",
        7 => "SIGBUS (bus error / unaligned access)",
        8 => "SIGFPE (arithmetic fault)",
        11 => "SIGSEGV (segmentation fault)",
        _ => "unknown signal",
    }
}

/// Installs the native-fault logger (v1.4).
///
/// Pre-opens `<data>/error.txt` and hooks SIGSEGV/SIGBUS/SIGILL/SIGFPE/
/// SIGABRT through `sigaction(SA_SIGINFO)`. The handler writes
/// `signal <n> (<name>) pc=0x... fault=0x...` through the pre-opened fd
/// with async-signal-safe `write(2)` — no allocation, no locks, no
/// unwinding — then restores SIG_DFL and re-raises so the system's
/// tombstone flow still reports the crash normally. Called from
/// `run_android` right after the data path is captured; the fd is closed
/// implicitly when the process dies.
///
/// Without this layer, a fault inside raylib/EGL/driver code never reaches
/// the Rust panic hook and the only evidence is the launcher's "app has
/// stopped". With it, the signal class lands in the same error.txt the
/// other diagnostic layers write — SIGSEGV there means "native, not
/// engine"; SIGABRT there means a Rust panic aborted (whose message the
/// hook wrote to the same file just before).
///
/// v1.4 adds `pc` (faulting instruction) and `fault` (the address the
/// kernel reports in `siginfo.si_addr`) — the two numbers that turn
/// "signal 11 SIGSEGV" into "SIGSEGV reading 0x0 from a JIT'd Lua store"
/// vs "SIGSEGV at pc near the VM entry" — without needing a debugger or
/// the OEM tombstone pipeline.
pub fn install_signal_logger() {
    let Some(root) = data_path() else {
        return;
    };
    let path = match CString::new(root.join("error.txt").to_string_lossy().as_bytes()) {
        Ok(p) => p,
        Err(_) => return,
    };
    // O_CREAT with mode: the variadic third arg only matters on O_CREAT;
    // 0o600 matches the private-data directory's permissions.
    let fd = unsafe {
        open(
            path.as_ptr(),
            O_WRONLY | O_CREAT | O_TRUNC | O_APPEND,
            0o600,
        )
    };
    if fd < 0 {
        return;
    }
    SIGNAL_FD.store(fd, Ordering::Relaxed);
    for sig in [4, 6, 7, 8, 11] {
        // bionic's sigaction: sa_flags first, then the handler union, mask,
        // restorer. libc models that layout; zeroed = empty mask, so the
        // blocking semantics match the signal() call this replaces.
        let act = libc::sigaction {
            sa_flags: libc::SA_SIGINFO,
            // Function pointers must go through *const () before usize on
            // newer rustc (function_casts_as_integer lint).
            sa_sigaction: native_signal_handler as *const () as usize,
            sa_mask: unsafe { std::mem::zeroed() },
            sa_restorer: None,
        };
        unsafe { libc::sigaction(sig, &act, std::ptr::null_mut()) };
    }
}

/// `(pc, fault address)` out of the SA_SIGINFO ucontext, per arch. Plain
/// field loads off the kernel-provided frame — safe inside a handler.
/// - aarch64 / arm: `mcontext_t.pc` (or `arm_pc`) + `mcontext_t.fault_address`
///   (bionic models the kernel's sigcontext 1:1; glibc names match).
/// - x86_64 (emulator): `gregs[REG_RIP]` + `gregs[REG_CR2]`.
#[inline]
fn fault_regs(uctx: *mut std::ffi::c_void) -> (usize, usize) {
    if uctx.is_null() {
        return (0, 0);
    }
    let uc = unsafe { &*(uctx as *const libc::ucontext_t) };
    #[cfg(target_arch = "aarch64")]
    {
        (
            uc.uc_mcontext.pc as usize,
            uc.uc_mcontext.fault_address as usize,
        )
    }
    #[cfg(target_arch = "arm")]
    {
        (
            uc.uc_mcontext.arm_pc as usize,
            uc.uc_mcontext.fault_address as usize,
        )
    }
    #[cfg(target_arch = "x86_64")]
    {
        (
            uc.uc_mcontext.gregs[libc::REG_RIP as usize] as usize,
            uc.uc_mcontext.gregs[libc::REG_CR2 as usize] as usize,
        )
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "x86_64")))]
    {
        let _ = uc;
        (0, 0)
    }
}

/// Appends `0x...` for `v` into `buf` at `used`; returns the new offset.
fn append_hex(buf: &mut [u8], mut used: usize, mut v: usize) -> usize {
    buf[used] = b'0';
    buf[used + 1] = b'x';
    used += 2;
    let mut digits = [0u8; 16];
    let mut n = 0;
    loop {
        digits[n] = b"0123456789abcdef"[v & 0xf];
        v >>= 4;
        n += 1;
        if v == 0 || n == digits.len() {
            break;
        }
    }
    for d in digits[..n].iter().rev() {
        if used >= buf.len() {
            break;
        }
        buf[used] = *d;
        used += 1;
    }
    used
}

/// The handler itself. Signal-safe by construction: it calls only `write`
/// and `raise`, touches only the pre-opened fd, a stack buffer, and the
/// `SIGNAL_FD` atomic, and never allocates. The SA_SIGINFO ucontext is read
/// synchronously (register fields of the kernel frame, no libc calls).
extern "C" fn native_signal_handler(
    sig: std::os::raw::c_int,
    _info: *mut libc::siginfo_t,
    uctx: *mut std::ffi::c_void,
) {
    // Format by hand: no fmt machinery in a signal handler.
    const PREFIX: &[u8] = b"usagi crash: signal ";
    let mut buf = [0u8; 192];
    buf[..PREFIX.len()].copy_from_slice(PREFIX);
    let mut used = PREFIX.len();
    let mut n = sig;
    if n <= 0 {
        n = -n;
    }
    let mut digits = [0u8; 3];
    let mut dcount = 0;
    loop {
        digits[dcount] = b'0' + (n % 10) as u8;
        dcount += 1;
        n /= 10;
        if n == 0 || dcount == digits.len() {
            break;
        }
    }
    for d in digits[..dcount].iter().rev() {
        buf[used] = *d;
        used += 1;
    }
    buf[used] = b' ';
    used += 1;
    for b in signal_name(sig).as_bytes() {
        if used >= buf.len() - 1 {
            break;
        }
        buf[used] = *b;
        used += 1;
    }
    // v1.4: pc + fault address. For SIGABRT (panic aborts) pc still points
    // into the aborting code path; the kernel supplies si_addr via ucontext
    // on the faulting signals.
    if uctx != std::ptr::null_mut() {
        const PC_TAG: &[u8] = b" pc=";
        for b in PC_TAG {
            if used >= buf.len() - 1 {
                break;
            }
            buf[used] = *b;
            used += 1;
        }
        let (pc, fault) = fault_regs(uctx);
        used = append_hex(&mut buf, used, pc);
        const FAULT_TAG: &[u8] = b" fault=";
        for b in FAULT_TAG {
            if used >= buf.len() - 1 {
                break;
            }
            buf[used] = *b;
            used += 1;
        }
        used = append_hex(&mut buf, used, fault);
    }
    if used < buf.len() {
        buf[used] = b'\n';
        used += 1;
    }

    let fd = SIGNAL_FD.load(Ordering::Relaxed);
    if fd >= 0 {
        unsafe {
            write(fd, buf.as_ptr() as *const std::ffi::c_void, used);
        }
    }
    // Restore the default disposition and re-raise so the crash keeps its
    // normal system-level reporting (tombstone, launcher dialog).
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        raise(sig);
    }
}

// ---- v1.3: on-screen boot-error screen ------------------------------------

unsafe extern "C" {
    /// raylib, linked statically into this cdylib. Used only by
    /// `show_boot_error_screen`, which runs after `InitWindow` would have
    /// already been reached (or not) by the failed boot path — see the
    /// guard inside.
    fn InitWindow(width: i32, height: i32, title: *const std::ffi::c_char);
    fn WindowShouldClose() -> bool;
    fn IsWindowReady() -> bool;
    fn BeginDrawing();
    fn EndDrawing();
    fn ClearBackground(color: Color);
    fn DrawText(text: *const std::ffi::c_char, x: i32, y: i32, font_size: i32, color: Color);
    fn GetTime() -> f64;
    fn SetTargetFPS(fps: i32);
    fn CloseWindow();
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

impl Color {
    const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Renders a boot error on the phone screen for ~12 s (v1.3).
///
/// The phone-only-user answer to "why won't it start": no adb, no PC, no
/// logcat — the actual reason shows up on screen. Best-effort and
/// conservative: never panics (errors are swallowed), skips InitWindow if a
/// window is already up (raylib refuses a second init), and closes cleanly.
///
/// Wrapped with raylib's default font (the only one guaranteed to exist
/// here — the session that loads game fonts is what failed).
pub fn show_boot_error_screen(text: &str) {
    // raylib's default font is ASCII; drop anything else instead of
    // printing tofu boxes.
    let sanitized: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect();
    let Ok(title) = CString::new("usagi boot error") else {
        return;
    };
    unsafe {
        if !IsWindowReady() {
            // On Android the dimensions are advisory; the backend sizes to
            // the ANativeWindow. 0x0 would be rejected on desktop, so pass
            // a sane nominal size.
            InitWindow(640, 480, title.as_ptr());
        }
        // Give the backend a moment if the surface isn't up yet; EGL setup
        // happens on the glue thread's first swap.
        let bg = Color::new(24, 24, 30, 255);
        let fg = Color::new(240, 240, 240, 255);
        let accent = Color::new(255, 90, 90, 255);
        let dim = Color::new(160, 160, 170, 255);
        let start = GetTime();
        let Ok(header) = CString::new("usagi boot error") else {
            return;
        };
        let Ok(hint) = CString::new("also saved to app files/error.txt (adb shell cat)") else {
            return;
        };
        SetTargetFPS(30);
        while GetTime() - start < 12.0 && !WindowShouldClose() {
            BeginDrawing();
            ClearBackground(bg);
            DrawText(header.as_ptr(), 24, 24, 24, accent);
            for (i, line) in wrap_text(&sanitized, 58).iter().enumerate() {
                // The hint line below starts at row 10; never draw over it.
                if i >= 9 {
                    break;
                }
                let Ok(line_c) = CString::new(line.as_str()) else {
                    continue;
                };
                DrawText(line_c.as_ptr(), 24, 72 + (i as i32) * 18, 14, fg);
            }
            DrawText(hint.as_ptr(), 24, 72 + 18 * 10, 12, dim);
            EndDrawing();
        }
        CloseWindow();
    }
}

/// Greedy word-wrap for the error screen. Splits on spaces first, then
/// hard-breaks any word longer than `width` so nothing runs off-screen.
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split(' ') {
            let mut word = word;
            loop {
                let sep_needed = !current.is_empty();
                let sep_len = usize::from(sep_needed);
                if word.len() + sep_len + current.len() <= width {
                    if sep_needed {
                        current.push(' ');
                    }
                    current.push_str(word);
                    break;
                }
                if current.is_empty() {
                    // Single word longer than the line: hard-break it.
                    let (head, rest) = word.split_at(width.min(word.len()));
                    lines.push(head.to_owned());
                    word = rest;
                    if word.is_empty() {
                        break;
                    }
                } else {
                    lines.push(std::mem::take(&mut current));
                }
            }
        }
        lines.push(std::mem::take(&mut current));
    }
    lines
}
