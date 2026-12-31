//! session/mod.rs (v3.2)
//!
//! The `Session` struct and the loop entry points. Concerns live in sibling
//! modules: lifecycle (boot + API install), frame (one frame), reload, reset,
//! shortcuts, actions, helpers.
//!
//! State lives on `Session` so frames drive identically on native (a
//! `while session.frame() {}` loop), on Android (the same blocking loop, run
//! from the cdylib's exported `main` — see `run_android`), and on emscripten
//! (handing the struct to `emscripten_set_main_loop_arg`, which yields to the
//! browser between frames). Avoiding a blocking native loop on emscripten is
//! what lets us drop ASYNCIFY entirely.
//!
//! Android: native_app_glue's `android_main` calls our C `main` (lib.rs
//! v1.0) synchronously on the EGL thread, so the desktop loop is correct
//! as-is — it must block for the lifetime of the Activity. `WindowShouldClose`
//! flips true when the OS destroys the app, so the loop exits cleanly and the
//! drop order below runs while the GL context is still alive. Dev-only
//! machinery (recorder, captures dir, reload watcher) is desktop-only by
//! cfg: an APK bundle is immutable and an Android device has no
//! developer filesystem.
//!
//! Field order is drop order: GPU resources (`rt`, `sprites`, `images`,
//! `recolor`, `shader`) must precede `thread` / `rl`, or `CloseWindow` kills
//! the GL context before the textures unload.

use crate::assets::{MusicLibrary, SfxLibrary, SpriteLibrary, SpriteSheet};
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use crate::capture::Recorder;
use crate::core::api::input::InputBridge;
use crate::core::lua::{GC_PAUSE, GC_STEPMUL, GC_STEPSIZE};
use crate::effect::Effects;
use crate::input;
use crate::pause::PauseMenu;
use crate::recolor::RecolorCache;
use crate::shader::ShaderManager;
use crate::vfs::VirtualFs;
#[cfg(target_os = "android")]
use crate::vfs::{Bundle, BundleBacked};

use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

mod actions;
mod frame;
mod helpers;
mod lifecycle;
mod reload;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
mod reload_watcher;
mod reset;
mod shortcuts;

/// The `~` debug overlay cycle (P2.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DebugOverlay {
    #[default]
    Off,
    Fps,
    Profiler,
}

use crate::config::Config;

/// The `config.fixed_update` accumulator. Pure logic, unit-tested in
/// `session/tests.rs`: deterministic dt sequences in, exact step counts and
/// the leftover-accumulator fraction out. Hitstop and pause skip accumulation
/// entirely (the frame loop gates before calling advance).
pub(crate) struct FixedStepper {
    acc: f32,
    /// True while an overrun episode is live: the log fires once per
    /// episode, not per frame.
    overrun_latched: bool,
    /// Steps run in the most recent frame (profiler readout, P2.9).
    last_steps: u32,
    /// The step size of the most recent frame (denominator for the acc
    /// fraction; 0 until the first fixed frame).
    last_step: f32,
}

impl FixedStepper {
    pub(crate) fn new() -> Self {
        Self {
            acc: 0.0,
            overrun_latched: false,
            last_steps: 0,
            last_step: 0.0,
        }
    }

    /// Fresh run (F5): the accumulator never crosses a reset.
    pub(crate) fn reset(&mut self) {
        *self = Self::new();
    }

    /// Feeds one rendered frame's scaled dt. Returns
    /// (steps to run, alpha for `_draw`, overran this frame). `alpha` =
    /// leftover/step (0..1) for interpolation; the remainder drops when the
    /// MAX_STEPS cap trips.
    pub(crate) fn advance(&mut self, scaled_dt: f32, step: f32) -> (u32, f32, bool) {
        self.acc += scaled_dt;
        self.last_step = step;
        let mut steps = 0;
        while self.acc >= step && steps < frame::MAX_STEPS {
            self.acc -= step;
            steps += 1;
        }
        let overran = self.acc >= step;
        if overran {
            self.acc = 0.0;
        }
        self.last_steps = steps;
        (steps, self.acc / step, overran)
    }

    /// The fixed-step readouts for the profiler overlay (P2.9/P2.11):
    /// (steps run this frame, leftover accumulator fraction). The steps
    /// count is written by frame() each frame; the accumulator fraction
    /// reads live.
    pub(crate) fn readout(&self) -> (u32, f32) {
        (self.last_steps, self.acc / self.last_step.max(f32::EPSILON))
    }

    /// True exactly when an overrun episode STARTS (the one-log-per-spiral
    /// latch): clears on the first clean frame.
    pub(crate) fn overrun_log_due(&mut self, overran: bool) -> bool {
        if overran {
            if self.overrun_latched {
                false
            } else {
                self.overrun_latched = true;
                true
            }
        } else {
            self.overrun_latched = false;
            false
        }
    }
}

/// Reads project config from the live session Lua VM plus text sources
/// (frontmatter + `usagi.conf`) on `vfs`. Errors flow into `last_error`
/// for the on-screen overlay; missing fields fall back to defaults. The
/// boot path uses `Config::read_text_sources` + `resolve` directly to
/// avoid re-parsing; this wrapper is used by the tests.
#[cfg(test)]
fn read_config(lua: &Lua, vfs: Option<&dyn VirtualFs>, last_error: &mut Option<String>) -> Config {
    let text = match vfs {
        Some(v) => Config::read_text_sources(v, true),
        None => Default::default(),
    };
    Config::resolve(lua, &text, Some(last_error))
}

/// All long-lived session state. Constructed once, frame() called once per
/// iteration. Owning everything (rather than holding references) lets us
/// pass a stable pointer to emscripten_set_main_loop_arg.
///
/// Field order matters: structs drop fields in declaration order, so GPU
/// resources (`rt`, `sprites`) must come before `rl`. Otherwise `rl`'s
/// `Drop` calls `CloseWindow` first, killing the GL context, and the
/// subsequent texture unloads segfault.
struct Session {
    // GPU resources: dropped first, while the GL context is still alive.
    rt: RenderTexture2D,
    sprites: Rc<std::cell::RefCell<SpriteSheet>>,
    images: Rc<std::cell::RefCell<SpriteLibrary>>,
    /// Recolored sprite / image copies. Owns `Texture2D`s, so it lives
    /// in the pre-`rl` block with `rt` / `sprites` / `images`. `Rc<RefCell>`
    /// so the persistent `gfx.*_swapped` closures share it with the session.
    recolor: Rc<std::cell::RefCell<RecolorCache>>,
    /// Owns the active post-process `Shader` (a GPU resource) so its
    /// `Drop` (UnloadShader) runs while the GL context is still alive.
    /// Must come before `rl` for the same reason `rt` does.
    shader: Rc<std::cell::RefCell<ShaderManager>>,
    /// Bundled monogram font. Used for all engine UI overlays
    /// (FPS, pause menu, error overlay) so layout
    /// doesn't break when the user supplies an unusually-sized custom
    /// font. Leaked to `'static` so closures can hold it; reclaimed at
    /// process exit.
    font: &'static Font,
    /// Font used by the Lua-facing text APIs (`gfx.text`,
    /// `gfx.text_ex`, `usagi.measure_text`). Points at the user's
    /// `font.png` if present at project root; otherwise aliases
    /// `font` so Lua code still renders.
    user_font: &'static Font,

    lua: Lua,
    usagi_tbl: LuaTable,
    update: Option<LuaFunction>,
    draw: Option<LuaFunction>,
    /// The subsystem tick seam's `run` function (`__usagi_tick.run`), cached
    /// per VM like `_update` / `_draw`. Re-fetched on the F5 VM swap; live
    /// reload never touches it (runtime files do not re-run).
    tick_run: Option<LuaFunction>,
    /// `config.fixed_update` accumulator (session-lifetime, not VM state:
    /// F5 resets it with the fresh run). Inert unless `fixed_update` is set.
    stepper: FixedStepper,
    /// The leftover-accumulator fraction passed to `_draw` as a second
    /// argument when `fixed_update` is set; `None` = today's one-arg call.
    draw_alpha: Option<f32>,

    /// Boot splash state (P2.12): active from session construction, the
    /// frame loop runs it before the pause menu and the game path until it
    /// fades out or the player presses anything. Session-lifetime, NOT VM
    /// state: F5 does not replay the branding.
    splash: crate::core::splash::Splash,

    /// Dev console (P2.4). Shared with the print shim and the
    /// `usagi.console_cmd` closure; the frame loop owns the eval seam.
    console: std::rc::Rc<std::cell::RefCell<crate::features::console::Console>>,
    /// The `~` debug overlay cycle (P2.9): off -> FPS -> profiler -> off.
    /// Replaces the old boolean show_fps.
    debug_overlay: DebugOverlay,
    /// The profiler overlay's data (P2.9): assembled once per frame at frame
    /// end from the diag sampler + the drained counters.
    profiler_snap: crate::core::diag::ProfilerSnapshot,
    /// The resolved `console_key` code (Ctrl is fixed). 0 = unset (no key
    /// resolves the config value; the console then never opens).
    console_key_code: u32,
    /// This frame's (update_ms, draw_ms) section timing (P2.9). Stamped
    /// inline in frame(); assembled into the snapshot after the blit.
    sections: (f32, f32),

    /// CPU snapshot of the most recently rendered frame, refreshed at
    /// the end of every `frame()` and read by `gfx.get_px(x, y)` in the
    /// next tick's `_update` and `_draw`. `None` on the first frame;
    /// `gfx.get_px` returns `nil` until the first snapshot exists.
    screen_pixels: Rc<std::cell::RefCell<Option<crate::pixels::Pixels>>>,

    /// Set by `gfx.get_px` when a game reads pixels. Drained by `frame()` to
    /// (re)start the readback TTL. Games that never call `get_px` pay zero
    /// GPU→CPU cost.
    screen_px_used: Rc<std::cell::Cell<bool>>,
    /// Remaining readback frames after the most recent `gfx.get_px`. Decrements
    /// each frame; when it reaches zero the stale snapshot is dropped so a
    /// later `get_px` returns nils (matching the "no snapshot yet" contract)
    /// rather than data from before the gap. `SCREEN_PX_TTL_FRAMES` bounds
    /// how long an abandoned readback keeps paying GPU→CPU cost.
    screen_px_ttl: u64,

    /// `audio` is leaked to give it a `'static` lifetime so `Sound<'static>`
    /// can be stored alongside it in the same struct without self-reference
    /// pain. The audio device lives for program lifetime anyway; this is
    /// not a real leak (process exit reclaims it).
    audio: Option<&'static RaylibAudio>,
    /// Shared sfx library. `Rc<RefCell>` lets persistent `sfx.*` closures
    /// be registered once at startup (callable from `_init`) and allows
    /// hot-reload to replace contents.
    sfx: Rc<std::cell::RefCell<SfxLibrary<'static>>>,
    /// `MusicLibrary` mutates on play/loop/stop/pause/update, so it
    /// lives behind an `Rc<RefCell>`. The session and the Lua-side
    /// `music.*` closures both hold an `Rc`, which lets the closures
    /// be registered once at startup (callable from `_init`) instead
    /// of being scoped per-frame like draw closures.
    music: Rc<std::cell::RefCell<MusicLibrary<'static>>>,

    last_error: Option<String>,
    /// One-shot guard for the display/scaling diagnostic, logged on the first
    /// frame (after the window size settles) rather than during setup.
    display_logged: bool,
    /// Last reported window size for the resize diagnostic (0,0 until the
    /// first frame, so the very first size always logs).
    last_window: (i32, i32),
    config: Config,

    /// Wall-clock seconds since the session started. Mirrored into the
    /// `usagi.elapsed` Lua field at the start of each frame, before
    /// `_update`. f64 to avoid f32 precision drift over hour-long runs.
    /// Behind an `Rc<Cell>` so the gfx registrations (the shader particle
    /// pool's spawn/draw closures) share the same fact without a second
    /// clock: the session stays the only writer.
    elapsed: Rc<std::cell::Cell<f64>>,

    /// The usagi_shapes effect store (Fire/Follow, docs/usagi_shapes.md).
    /// The Lua closures push through the same Rc (see GfxCtx::fx); the
    /// frame's draw scope renders (and prunes) after `_draw` returns.
    fx: Rc<std::cell::RefCell<crate::core::api::gfx::fx::FxStore>>,

    /// Engine-level juice state (hitstop, screen shake, flash, slow_mo)
    /// driven by the `effect.*` Lua API. Decayed once per frame in
    /// `frame()` (gated on the pause overlay being closed), then read
    /// from the update gate, dt scaler, blit, and post-draw overlay.
    effects: Rc<std::cell::RefCell<Effects>>,

    /// Bus levels (P2.2): shared cell behind the `audio.*` Lua closures and
    /// the frame-loop duck ramp. The sfx/music libraries receive applied
    /// values (`apply_bus`), never a borrow of this cell.
    buses: Rc<std::cell::RefCell<crate::core::assets::Buses>>,
    /// Most recent palette index passed to `gfx.clear`. Read by the
    /// blit when shake is active so the strips exposed at the edges
    /// of the shifted RT are filled with the game's bg color rather
    /// than letterbox black. Defaults to 0 (black) so a game that
    /// never calls `gfx.clear` gets the prior behavior. `Rc<Cell>`
    /// so the persistent `gfx.clear` closure shares it with the session.
    last_clear: Rc<std::cell::Cell<i32>>,

    /// Engine-level pause overlay. While `pause.open` is true, `_update`
    /// is skipped but `_draw` still runs each frame; the pause overlay
    /// renders on top of whatever `_draw` produced. The current music track
    /// is paused on menu open and resumed on close.
    pause: PauseMenu,
    /// Shared cells backing the Lua `input.*` API: the latest input
    /// snapshot, current cursor visibility, and any pending visibility
    /// toggle that the frame loop needs to apply via `&mut rl`.
    input_bridge: InputBridge,
    /// Logs gamepad connect / disconnect / hot-swap events so the
    /// player can see what the engine sees. Useful when face buttons
    /// feel wrong: the printed name is the only knob
    /// `GamepadFamily::detect` reads, so a name that doesn't contain
    /// any of the Nintendo / PlayStation substrings gets the Xbox
    /// fallback layout.
    gamepad_probe: input::GamepadProbe,
    /// Per-frame snapshot of analog-stick axis values, consumed by
    /// `action_pressed` / `action_released` so menus can be navigated
    /// with the stick (edge-detected, just like the d-pad).
    axis_edges: input::AxisEdgeTracker,
    /// Finger tracker feeding `InputState::sample`. Roll happens inside the
    /// sample (one per frame); slots are 1-based and stable per finger id.
    touch_tracker: input::FingerTracker,
    /// Virtual touch-control buttons drawn over the frame. `None` when the
    /// v4.4 `show_touch_controls` selection excludes this device (or the
    /// `touch_*.png` sprites are missing — the overlay degrades to nothing).
    /// Reused across frames; `hit_test` runs once per frame before `sample`.
    touch_overlay: Option<input::TouchOverlay>,
    /// Mask of inputs the player was holding while the pause menu was
    /// open or as it closed. Suppressed from the Lua-facing
    /// `InputState` until each release, so a BTN1/BTN2 press that
    /// exits the menu doesn't fire in `_update` the same frame.
    input_swallow: input::InputSwallow,
    /// True while the window/tab is unfocused and `config.pause_on_focus_lost`
    /// is enabled. Pauses update and music without opening the pause menu,
    /// and auto-resumes on focus regain (unless the pause menu is open).
    focus_paused: bool,
    /// In-game rolling GIF recorder: always holding the last ~5s of
    /// rendered frames in memory; F9 / Cmd+G writes the current buffer
    /// out. Native-only since emscripten has no real filesystem and the
    /// Android bundle is immutable.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    recorder: Recorder,
    /// Where the recorder and screenshot helper write their `*.gif`
    /// and `*.png` files. Defaults to the user's Downloads dir
    /// (`directories::UserDirs::download_dir()`) so shipped binaries
    /// land captures somewhere the player can find regardless of the
    /// exe's launch cwd. Captured at session creation so we don't
    /// depend on CWD changes mid-session.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    captures_dir: std::path::PathBuf,
    /// Filename prefix for capture files. Derived from the resolved
    /// `game_id` so artifacts read as `<game>-YYYYMMDD-HHMMSS.gif`
    /// (e.g. `snake-...gif`). Stored on the session so the prefix
    /// can't drift across captures within one run.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    capture_prefix: String,
    /// Per-game settings loaded from disk (or localStorage on web)
    /// at boot. Held on the session so the global mute hotkey can
    /// flip the volume in-place and persist the change.
    settings: crate::settings::Settings,
    /// Per-game keyboard overrides. Read by `input::action_*`; the
    /// pause menu's Configure Keys flow writes through here.
    keymap: crate::keymap::Keymap,
    /// Per-game gamepad overrides for BTN1/BTN2/BTN3. Sibling to
    /// `keymap`; the pause menu's Configure Gamepad flow writes
    /// through here.
    pad_map: crate::pad_map::PadMap,
    /// Custom pause-menu items registered from Lua via
    /// `usagi.menu_item`. Cleared automatically before each `_init`
    /// re-run so the script's registrations always land on a fresh
    /// slate. Shared with the Lua side via Rc<RefCell>.
    menu_items: crate::menu_items::MenuItemStore,
    /// Mirror of `settings.fullscreen` that Lua reads / flips via
    /// `usagi.is_fullscreen` / `usagi.toggle_fullscreen`. The actual
    /// raylib toggle and settings.json write happen at the next frame
    /// start (see `apply_lua_fullscreen_request`), since the Lua
    /// closures don't carry a `&mut RaylibHandle`.
    fullscreen_state: Rc<std::cell::Cell<bool>>,
    /// Set to true by `usagi.quit()`. ORed with `should_quit` at the
    /// top of each `frame()` so the loop terminates on the next
    /// iteration, matching the existing pause-menu Quit and Shift+Esc
    /// paths.
    lua_quit_requested: Rc<std::cell::Cell<bool>>,
    /// Resolved game id, kept on the session so settings writes
    /// (mute toggles) can address the same per-game storage as save
    /// data. Cloned out of the resolver since `register_save_api`
    /// consumes the original.
    game_id: crate::game_id::GameId,
    /// Set by Shift+Esc in dev to request a clean exit out of the
    /// frame loop. `frame()` checks it before doing any per-frame work.
    should_quit: bool,
    /// Mirror of the `dev` argument to `Session::new`. Stored so
    /// `frame()` can gate the Shift+Esc quit shortcut without taking
    /// `dev` as a parameter on every method.
    dev: bool,

    vfs: Rc<dyn VirtualFs>,
    reload: bool,
    /// Dev-mode filesystem watcher. `maybe_reload_assets` drains it once per
    /// frame. `None` on web, on Android (the APK bundle is immutable), on
    /// non-dev, or when watcher init failed at boot (logs a warning there).
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    reload_watcher: Option<reload_watcher::ReloadWatcher>,
    /// `.lua` paths (slash-relative to the project root) that changed since
    /// the last successful reload. The compile gate checks every one of them
    /// before applying a reload; entries are dropped when a reload succeeds
    /// (or fails at runtime — the files ran either way) and kept when a
    /// syntax error skips it, so edits saved while the project was broken
    /// all apply on the next good save.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    pending_lua: std::collections::BTreeSet<String>,

    /// The reload-relevant mtimes as of the last applied reload. The
    /// debouncer collapses every raw inotify event — the engine's own reads
    /// included — into one kind-less `Any` per path, so without this manifest
    /// a dev session reloads forever (each reload reads main.lua, the read
    /// fires the watcher, the watcher reloads). Captured after `_init` and
    /// re-captured after every applied reload; the gate lives in
    /// `session/reload.rs`.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    reload_snapshot: reload::ReloadSnapshot,

    /// Verbose-mode per-frame sampler. Pushes one entry per `frame()`
    /// call and flushes a summary line once a second when
    /// `USAGI_VERBOSE=1`. Inert otherwise.
    diag: crate::diag::Sampler,

    /// Per-frame heap overshoot guard (see `core::lua::HeapGuard`).
    /// Force-collects when the Lua heap sustains far above its recent
    /// low-water mark, whatever the pacing constants or the mode. Silent
    /// in healthy runs.
    gc_guard: crate::core::lua::HeapGuard,

    /// The boot splash logo texture, decoded lazily from the embedded
    /// default icon on the first splash frame (zero cost when `splash = false`
    /// or after the splash is done). GPU resource: declared before `rl` so
    /// the drop order invariant holds.
    splash_logo: Option<Texture2D>,
    /// The named render-target registry (P3.1). The owners Vec carries the
    /// unload-on-drop handles; declared before `rl` per the invariant.
    targets: std::rc::Rc<std::cell::RefCell<crate::core::targets::TargetRegistry>>,
    /// The per-sprite shader pool (P3.3). Loaded `Shader` handles live for
    /// the session (no unload); declared before `rl` per the invariant.
    sprite_shaders:
        std::rc::Rc<std::cell::RefCell<crate::core::sprite_shaders::SpriteShaderRegistry>>,
    /// The shader-chain intermediates (P3.2). GPU resources: declared
    /// before `rl`. Created lazily the first frame a chain runs; sized to
    /// the chain length.
    chain_temps: Vec<RenderTexture2D>,

    // Raylib handle last: drops after every GPU resource above, so
    // `CloseWindow` runs only once textures/render targets are unloaded.
    thread: RaylibThread,
    rl: RaylibHandle,
}

impl Session {
    /// Emits the verbose-mode startup snapshot. One-shot, called from
    /// `run()` after `Session::new` finishes (so `_init` has executed
    /// and the Lua heap reflects steady-state). No-op when
    /// `USAGI_VERBOSE` isn't set.
    fn emit_startup_snapshot(&self) {
        if !crate::msg::dbg_enabled() {
            return;
        }
        let script_name = self.vfs.script_name();
        let snap = crate::diag::StartupSnapshot {
            build_profile: crate::diag::StartupSnapshot::build_profile(),
            platform: crate::api::current_platform(),
            gc_pause: GC_PAUSE,
            gc_stepmul: GC_STEPMUL,
            gc_stepsize: GC_STEPSIZE,
            game_w: self.config.resolution.w,
            game_h: self.config.resolution.h,
            pixel_perfect: self.config.pixel_perfect,
            sprite_size: self.config.sprite_size,
            pause_menu: self.config.pause_menu,
            // `palette_mtime` is only populated when a `palette.png`
            // exists in the project; the default Pico-8 palette has no
            // mtime.
            palette_custom: self.vfs.palette_mtime().is_some(),
            // `user_font` aliases `font` when no `font.png` is present.
            // Compare addresses to distinguish "bundled" from "custom".
            font_custom: !std::ptr::eq(self.user_font as *const _, self.font as *const _),
            script_name: &script_name,
            lua_heap_bytes: self.lua.used_memory(),
        };
        snap.emit();
    }

    /// Whether or not the GIF recorder is set to run, which is only
    /// true if the gif_length config value is greater than 0 and in dev mode.
    /// It's meant to be used by devs, not players, to easily share GIFs of the game.
    /// Since there is overhead to it always running, it's only in dev mode.
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    fn is_recorder_enabled(&self) -> bool {
        self.dev && self.config.gif_length > 0.
    }
}

/// Runs a Usagi game session. The `vfs` supplies the script, sprites, and
/// sfx (either from disk or a fused bundle). When `dev` is true AND the
/// vfs supports reload, files are re-read on mtime change. F5 always
/// resets state via `_init()`.
// No CLI on the web/Android runtimes, so no caller exists there; the
// desktop bin and launcher are the only entry points.
#[cfg_attr(any(target_os = "emscripten", target_os = "android"), allow(dead_code))]
pub fn run(vfs: Rc<dyn VirtualFs>, dev: bool, force_fullscreen: bool) -> crate::Result<()> {
    let session = Session::new(vfs, dev, force_fullscreen)?;
    // Pinned env summary under USAGI_VERBOSE=1. After `Session::new`
    // returns so `_init` has run and the heap-after-init reading is
    // steady-state.
    session.emit_startup_snapshot();

    #[cfg(target_os = "emscripten")]
    {
        run_emscripten(Box::new(session));
        // emscripten unwinds the call stack via the JS event loop, so we
        // never get past set_main_loop_arg in practice. Satisfy the type.
        return Ok(());
    }

    #[cfg(not(target_os = "emscripten"))]
    {
        let mut session = session;
        while session.frame() {}
        Ok(())
    }
}

/// Android session entry (NativeActivity first ship).
///
/// Called from the exported `main` in `lib.rs` (v1.3), which raylib's
/// `android_main` invokes on the glue thread — the thread that owns the EGL
/// context, so `Session::new`'s `InitWindow` lands correctly and the frame
/// loop below drives `PollInputEvents` through `EndDrawing` exactly like a
/// desktop raylib Android game. `main` also owns the panic hook, the
/// native-fault logger, and the on-screen boot-error this boot path's
/// failures land in.
///
/// Boot order is load-bearing:
/// 1. Capture the app-private data path FIRST — `Session::new` loads
///    settings/keymap/pad_map before the window opens, and every one of
///    those reads goes through `save_dir`, which on Android keys off the
///    captured path. The native-fault logger installs right after: it
///    pre-opens `error.txt` under that path (v1.3).
/// 2. Read `game.usagi` from the APK's `assets/` into memory and
///    deserialize — no disk extraction, so nothing can go stale when a
///    new APK replaces an old one.
/// 3. Boot the session and run the desktop loop unchanged. The loop MUST
///    block for the Activity's lifetime (that is what native_app_glue's
///    `android_main` expects of `main`); `WindowShouldClose` turns true on
///    APP_CMD_DESTROY, the Session drops its GPU resources while the
///    context is alive, and `CloseWindow` finishes the Activity.
///
/// The desktop knobs are pinned: there is no CLI on Android, the bundle is
/// immutable so `dev` mode is impossible, and fullscreen is meaningless
/// (the Activity window IS the screen).
#[cfg(target_os = "android")]
pub fn run_android() -> crate::Result<()> {
    let data_root =
        crate::core::platform::android::install_data_path().map_err(crate::Error::Cli)?;
    // Breadcrumb: logcat shows the exact path every diagnostic and every
    // save/settings/keymap/pad-map file lives under, so an on-device crash
    // turns into a copy-pasteable `adb shell cat` command instead of a
    // guessed package name.
    crate::msg::info!("boot: data path = {}", data_root.display());
    // The data path is live: drop any error.txt left by a previous failed
    // boot so a successful launch doesn't keep reporting an old crash.
    crate::core::platform::android::clear_boot_error();
    // Native faults (SIGSEGV & co) can't reach the panic hook; from here on
    // their signal class lands in the same error.txt (v1.3).
    crate::core::platform::android::install_signal_logger();

    let bytes = crate::core::platform::android::load_apk_asset("game.usagi")
        .map_err(|e| crate::Error::Cli(format!("reading APK asset game.usagi: {e}")))?;
    let bundle = Bundle::deserialize(&mut std::io::Cursor::new(&bytes))
        .map_err(|e| crate::Error::Cli(format!("parsing game.usagi bundle: {e}")))?;
    crate::msg::info!(
        "bundle: {} file(s), {} bytes (from APK assets)",
        bundle.file_count(),
        bundle.total_bytes()
    );

    let vfs: Rc<dyn VirtualFs> = Rc::new(BundleBacked::new(bundle));
    let session = Session::new(vfs, false, false)?;
    // Breadcrumb: marks the point after window + Lua VM + conf/main.lua boot.
    // A crash between the two `boot:` lines above and here happened during
    // session creation; `error.txt` (signal logger) carries the fault class.
    crate::msg::info!("boot: session ready, entering frame loop");
    session.emit_startup_snapshot();

    let mut session = session;
    while session.frame() {}
    Ok(())
}

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    fn emscripten_set_main_loop_arg(
        func: extern "C" fn(*mut std::ffi::c_void),
        arg: *mut std::ffi::c_void,
        fps: i32,
        simulate_infinite_loop: i32,
    );
}

#[cfg(target_os = "emscripten")]
extern "C" fn frame_callback(arg: *mut std::ffi::c_void) {
    // SAFETY: `arg` was set in `run_emscripten` from `Box::into_raw(Box<Session>)`
    // and is exclusively owned by the loop. No other code touches it.
    let session: &mut Session = unsafe { &mut *(arg as *mut Session) };
    session.frame();
}

#[cfg(target_os = "emscripten")]
fn run_emscripten(session: Box<Session>) {
    // `Box::into_raw` gives us a stable pointer; the browser owns the
    // pointer for the rest of the program (the tab being closed reclaims
    // it). simulate_infinite_loop=1 tells emscripten to throw a JS
    // unwinding exception so control never returns to us.
    let session_ptr = Box::into_raw(session) as *mut std::ffi::c_void;
    unsafe {
        emscripten_set_main_loop_arg(
            frame_callback,
            session_ptr,
            0, // fps; 0 = drive at requestAnimationFrame rate (matches refresh)
            1, // simulate_infinite_loop
        );
    }
}

#[cfg(test)]
mod tests;
