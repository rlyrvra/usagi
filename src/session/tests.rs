//! session/tests.rs (v1.7)
//!
//! Headless only: initial window scale, the GC-constant guards, `_config()`
//! resolution including the frontmatter dimension seed, and the reload
//! watcher's path classifier (flags + the compile gate's `lua_paths`).
//! The quit-flag test lives in `core/api/usagi/tests.rs`.
use super::helpers::{initial_window_scale, seed_dimensions};
use super::*;
use crate::config::Resolution;
use crate::core::api::setup_api;
use crate::core::lua::{GC_PAUSE, GC_STEPMUL, GC_STEPSIZE};

#[test]
fn initial_scale_fits_display_by_integer() {
    let res = Resolution { w: 320.0, h: 180.0 };
    // 0.66 * 1080 / 180 = 3.96, nudged past 4 by FIT_EPSILON -> 4
    assert_eq!(initial_window_scale(res, 1920, 1080), 4);
}

#[test]
fn initial_scale_does_not_undershoot_on_exact_multiples() {
    let default_res = Resolution { w: 320.0, h: 180.0 };
    let doubled_res = Resolution { w: 640.0, h: 360.0 };
    let default_scale = initial_window_scale(default_res, 1920, 1080);
    let doubled_scale = initial_window_scale(doubled_res, 1920, 1080);
    assert_eq!(default_res.w * default_scale as f32, 1280.0);
    assert_eq!(doubled_res.w * doubled_scale as f32, 1280.0);
}

#[test]
fn initial_scale_grows_low_res_games() {
    // A tiny game should still open large, not at a fixed small scale.
    let res = Resolution { w: 64.0, h: 64.0 };
    assert!(initial_window_scale(res, 1920, 1080) >= 10);
}

#[test]
fn initial_scale_never_below_one() {
    // Game larger than the display still returns 1 (caller maximizes).
    let res = Resolution {
        w: 1920.0,
        h: 1080.0,
    };
    assert_eq!(initial_window_scale(res, 1280, 720), 1);
}

/// Encoded form of `0` for any GC param in Lua 5.5. Lua's
/// `luaO_codeparam` maps `0% → 0`, and that byte makes
/// `luaO_applyparam` return `0` for any input — which is what
/// drives the over-collection / framerate regression. None of our
/// constants should ever encode to this.
const GC_PARAM_ZERO_ENCODED: i32 = 0;

#[test]
fn gc_constants_never_encode_to_zero() {
    // The Lua 5.5 GC params are sticky: a `0` from us turns into a
    // `0%` heap-growth threshold (PAUSE), zero step work
    // (STEPMUL), or a single-byte step (STEPSIZE). All three
    // cripple the collector. This test is a code-level guard so a
    // future "just zero them out" refactor fails at `cargo test`
    // rather than as a perf regression in someone's published game.
    assert_ne!(
        GC_PAUSE, GC_PARAM_ZERO_ENCODED,
        "GC_PAUSE = 0 causes per-allocation full collection"
    );
    assert_ne!(
        GC_STEPMUL, GC_PARAM_ZERO_ENCODED,
        "GC_STEPMUL = 0 stalls incremental progress"
    );
    assert_ne!(
        GC_STEPSIZE, GC_PARAM_ZERO_ENCODED,
        "GC_STEPSIZE = 0 reduces each step to a single byte"
    );
}

/// Lua 5.5's incremental GC params have no LuaJIT equivalent, and `new_lua`
/// skips `gc_inc` entirely under that backend (core/lua/vm.rs). There is no
/// tuned-vs-zero comparison to make there. Gate mirrors the production gate.
#[cfg(not(feature = "luajit"))]
#[test]
fn gc_params_are_meaningfully_faster_than_zero_zero_zero() {
    // Behavioral check that complements `gc_constants_never_encode_to_zero`:
    // run an allocation-heavy Lua workload under our params and under the
    // broken `(0, 0, 0)` settings, and assert ours finishes at least 1.5x
    // faster. In practice the ratio is 3-5x; the threshold is loose to
    // tolerate CI jitter. Headless: no window, no raylib, just the Lua VM.
    fn alloc_loop_time(lua: &Lua) -> std::time::Duration {
        // Short-lived tables in a tight loop: `_` is reassigned each
        // iteration so the previous table is immediately unreachable. With
        // PAUSE=0 the collector chases every allocation; with the engine's
        // tuned params the loop runs to completion before the GC kicks in.
        let start = std::time::Instant::now();
        lua.load(
            r#"
            for i = 1, 20000 do
                local _ = { x = i, y = -i, label = "row" }
            end
            "#,
        )
        .exec()
        .unwrap();
        start.elapsed()
    }
    let lua_ours = Lua::new();
    lua_ours.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
    let lua_broken = Lua::new();
    lua_broken.gc_inc(0, 0, 0);
    // Warm-up: load the JIT-less interpreter caches so the first measured
    // run isn't penalized vs the second.
    let _ = alloc_loop_time(&lua_ours);
    let _ = alloc_loop_time(&lua_broken);
    let ours = alloc_loop_time(&lua_ours);
    let broken = alloc_loop_time(&lua_broken);
    assert!(
        broken > ours.mul_f32(1.5),
        "with the engine's tuned GC params the workload should be at least 1.5x faster than gc_inc(0,0,0); got ours={ours:?}, broken={broken:?}"
    );
}

#[test]
fn config_returns_title_field() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        function _config()
          return { name = "Hello, Usagi!" }
        end
        "#,
    )
    .exec()
    .unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert_eq!(config.name.as_deref(), Some("Hello, Usagi!"));
    assert!(err.is_none());
}

#[test]
fn config_returns_pixel_perfect_field() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load("function _config() return { pixel_perfect = false } end")
        .exec()
        .unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert_eq!(config.pixel_perfect, crate::config::PixelPerfect::Off);
    assert!(err.is_none());
}

#[test]
fn config_pause_menu_field_round_trips() {
    // Default: pause_menu is on. Setting to false flips it. Setting
    // to true is redundant but should still parse.
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let mut err = None;
    assert!(read_config(&lua, None, &mut err).pause_menu);
    lua.load("function _config() return { pause_menu = false } end")
        .exec()
        .unwrap();
    assert!(!read_config(&lua, None, &mut err).pause_menu);
}

#[test]
fn missing_config_pixel_perfect_defaults_to_false() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert_eq!(
        config.pixel_perfect,
        crate::config::PixelPerfect::Off,
        "default should be pixel-perfect off (fill the window)"
    );
}

/// Regression: `_config()` returning a table without `pixel_perfect`
/// must keep the default value. mlua coerces missing/nil to
/// `Ok(false)` for `bool` fields, so the read path has to use
/// `Option<bool>` to preserve "field absent → keep default".
#[test]
fn config_without_pixel_perfect_field_keeps_default() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(r#"function _config() return { name = "Game" } end"#)
        .exec()
        .unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert_eq!(
        config.pixel_perfect,
        Config::default().pixel_perfect,
        "missing pixel_perfect field must not override the default"
    );
    assert_eq!(config.name.as_deref(), Some("Game"));
    assert!(err.is_none());
}

#[test]
fn missing_config_returns_defaults() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert!(config.name.is_none());
    assert!(err.is_none());
}

#[test]
fn config_with_no_name_field_leaves_name_unset() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load("function _config() return {} end").exec().unwrap();
    let mut err = None;
    let config = read_config(&lua, None, &mut err);
    assert!(config.name.is_none());
    assert!(err.is_none());
}

#[test]
fn config_runtime_error_is_recorded() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(r#"function _config() error("bad config") end"#)
        .exec()
        .unwrap();
    let mut err = None;
    let _ = read_config(&lua, None, &mut err);
    let stored = err.expect("error should have been recorded");
    assert!(stored.starts_with("_config: "), "got: {stored}");
    assert!(stored.contains("bad config"), "got: {stored}");
}

#[test]
fn config_returning_non_table_is_recorded() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(r#"function _config() return 42 end"#)
        .exec()
        .unwrap();
    let mut err = None;
    let _ = read_config(&lua, None, &mut err);
    assert!(err.is_some());
}

/// Regression: top-level code reading `usagi.GAME_W` must see the
/// frontmatter value, not the engine default. This is the load-order
/// footgun the text config seed fixes: the seed writes the real dims
/// before the script chunk runs.
#[test]
fn frontmatter_seeds_game_w_before_script_runs() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.lua");
    std::fs::write(&main, "-- game_width = 400\nW = usagi.GAME_W\n").unwrap();
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let vfs = crate::vfs::FsBacked::from_script_path(&main);
    seed_dimensions(
        &lua,
        &Config::from_text(&Config::read_text_sources(&vfs, false)),
    )
    .unwrap();
    lua.load(std::fs::read_to_string(&main).unwrap())
        .exec()
        .unwrap();
    assert_eq!(lua.globals().get::<f32>("W").unwrap(), 400.0);
}

#[cfg(not(target_os = "emscripten"))]
mod reload_classifier {
    use super::reload_watcher::{ReloadFlags, classify, should_skip};
    use std::path::Path;

    fn flags_for(path: &str) -> ReloadFlags {
        let mut f = ReloadFlags::default();
        classify(Path::new(path), &mut f);
        f
    }

    #[test]
    fn classify_lua_file_sets_lua_only() {
        let f = flags_for("main.lua");
        assert!(f.lua, "a .lua path must set lua");
        assert!(!f.data && !f.palette && !f.sprites_png);
    }

    #[test]
    fn classify_data_file_sets_data_only() {
        let f = flags_for("data/levels/01.json");
        assert!(f.data, "a data/ path must set data");
        assert!(!f.lua && !f.sprites_png && !f.sfx);
    }

    #[test]
    fn classify_root_assets_route_to_their_library() {
        assert!(flags_for("sprites.png").sprites_png);
        assert!(flags_for("palette.png").palette);
    }

    #[test]
    fn classify_subdir_assets_route_to_their_library() {
        assert!(flags_for("sprites/hero.png").sprites_dir);
        assert!(flags_for("sfx/jump.wav").sfx);
        assert!(flags_for("music/track.ogg").music);
        assert!(flags_for("shaders/blur.fs").shaders);
    }

    #[test]
    fn should_skip_rejects_dot_and_build_dirs() {
        assert!(should_skip(Path::new(".git/hook.lua")));
        assert!(should_skip(Path::new("target/debug/foo.lua")));
        assert!(should_skip(Path::new("node_modules/pkg/index.lua")));
        assert!(should_skip(Path::new(".hidden.lua")));
        assert!(!should_skip(Path::new("main.lua")));
        assert!(!should_skip(Path::new("data/foo.json")));
    }

    #[test]
    fn classify_accumulates_multiple_flags() {
        // classify never resets; three calls in a row build up the union.
        let mut f = ReloadFlags::default();
        classify(Path::new("main.lua"), &mut f);
        classify(Path::new("data/x.json"), &mut f);
        classify(Path::new("sfx/jump.wav"), &mut f);
        assert!(f.lua && f.data && f.sfx);
    }

    /// The compile gate's input: every `.lua` event must land its
    /// slash-relative path in `lua_paths`, normalized for
    /// `VirtualFs::read_file` (which rejects backslashes, so Windows watcher
    /// paths are converted at the watcher).
    #[test]
    fn classify_collects_lua_paths_forward_slashed() {
        let mut f = ReloadFlags::default();
        classify(Path::new("main.lua"), &mut f);
        classify(Path::new("sub/dir/enemy.lua"), &mut f);
        classify(Path::new("data/levels.json"), &mut f);
        assert_eq!(
            f.lua_paths,
            vec![
                Path::new("main.lua").to_path_buf(),
                Path::new("sub/dir/enemy.lua").to_path_buf()
            ]
        );
        // Non-lua events never contribute paths.
        let mut f = ReloadFlags::default();
        classify(Path::new("sprites/hero.png"), &mut f);
        assert!(f.lua_paths.is_empty());
    }

    /// A Windows-shaped watcher path (backslash separators) still yields a
    /// forward-slash relative path the VFS accepts.
    #[test]
    fn classify_normalizes_windows_separators() {
        let mut f = ReloadFlags::default();
        classify(Path::new("sub\\dir\\enemy.lua"), &mut f);
        assert_eq!(
            f.lua_paths,
            vec![Path::new("sub/dir/enemy.lua").to_path_buf()]
        );
        assert!(f.lua);
    }
}

// ==================== FixedStepper (v1.7, P2.11) ====================

use super::FixedStepper;
use super::frame::MAX_STEPS;

/// The plan's deterministic dt sequence (docs/0003 P2.11): feed 1/30, 1/144,
/// 1/20 through the stepper and assert exact step counts and alpha values.
/// These are the measurement that proves frame-rate independence without a
/// window: the frame loop runs `steps` copies of (seam, _update) per frame.
#[test]
fn stepper_deterministic_dt_sequence() {
    let step = 1.0_f32 / 60.0;
    let mut s = FixedStepper::new();
    // 1/30 s frame: exactly 2 steps, no leftover.
    let (steps, alpha, overran) = s.advance(1.0 / 30.0, step);
    assert_eq!(steps, 2, "a 1/30 frame is exactly two 1/60 steps");
    assert!((alpha - 0.0).abs() < 1e-6, "no leftover, alpha = {alpha}");
    assert!(!overran);
    // 1/144 s frame: 0 steps, alpha = (1/144) / (1/60) = 60/144 = 0.416666.
    let (steps, alpha, overran) = s.advance(1.0 / 144.0, step);
    assert_eq!(steps, 0, "a 1/144 frame cannot complete a 1/60 step");
    assert!((alpha - 60.0 / 144.0).abs() < 1e-4, "alpha = {alpha}");
    assert!(!overran);
    // 1/20 s frame: 3 steps (0.05 = 3 x 0.01666 + 0.00002 leftover).
    let (steps, _alpha, overran) = s.advance(1.0 / 20.0, step);
    assert_eq!(steps, 3, "a 1/20 frame is three 1/60 steps");
    assert!(!overran);
}

#[test]
fn stepper_accumulates_across_short_frames() {
    // 1/144 frames: two owe nothing (2/144 < 1/60), the third crosses
    // (3/144 > 1/60) and keeps the leftover under the step, the fourth
    // adds to that leftover without crossing again.
    let step = 1.0_f32 / 60.0;
    let mut s = FixedStepper::new();
    let (steps, _, _) = s.advance(1.0 / 144.0, step);
    assert_eq!(steps, 0, "1/144 alone cannot complete a 1/60 step");
    let (steps, _, _) = s.advance(1.0 / 144.0, step);
    assert_eq!(steps, 0, "2/144 < 1/60");
    let (steps, alpha, _) = s.advance(1.0 / 144.0, step);
    assert_eq!(steps, 1, "3 x 1/144 > 1/60");
    assert!(
        (alpha - (3.0 / 144.0 - 1.0 / 60.0) / (1.0 / 60.0)).abs() < 1e-4,
        "leftover fraction after the crossed step"
    );
    let (steps, _, _) = s.advance(1.0 / 144.0, step);
    assert_eq!(steps, 0, "the leftover plus 1/144 is still under a step");
}

#[test]
fn stepper_caps_at_max_steps_and_drops_remainder() {
    let step = 1.0_f32 / 60.0;
    let mut s = FixedStepper::new();
    // A pathological 1-second frame: MAX_STEPS (5) and the remainder drops.
    let (steps, alpha, overran) = s.advance(1.0, step);
    assert_eq!(steps, MAX_STEPS);
    assert_eq!(alpha, 0.0, "the dropped remainder reads as alpha 0");
    assert!(overran, "the cap tripped");
    // The log fires once per episode: true on entry, false while it
    // persists, false again after a clean frame.
    assert!(s.overrun_log_due(true));
    assert!(!s.overrun_log_due(true));
    assert!(!s.overrun_log_due(false));
    assert!(s.overrun_log_due(true), "a new episode logs again");
}

#[test]
fn stepper_alpha_matches_leftover_fraction() {
    let step = 1.0_f32 / 60.0;
    let mut s = FixedStepper::new();
    // Two steps (2/60) then a 1/120 frame: leftover = 1/120 - ... walk it:
    // 1/120 accumulates under the step; alpha = (1/120) / (1/60) = 0.5.
    s.advance(2.0 / 60.0, step);
    let (steps, alpha, _) = s.advance(1.0 / 120.0, step);
    assert_eq!(steps, 0);
    assert!((alpha - 0.5).abs() < 1e-4, "alpha = {alpha}");
}

#[test]
fn stepper_reset_clears_the_accumulator() {
    let step = 1.0_f32 / 60.0;
    let mut s = FixedStepper::new();
    s.advance(1.0 / 120.0, step);
    s.reset();
    let (steps, alpha, _) = s.advance(0.0, step);
    assert_eq!(steps, 0, "nothing accumulated across the reset");
    assert_eq!(alpha, 0.0);
}

#[test]
fn reload_snapshot_diffs_real_changes_not_reads() {
    // The v2.2 reload-storm fix: the debouncer's events carry no kind, so
    // the gate must decide "did anything actually change" from mtimes. The
    // engine reads main.lua every frame-ish and on every reload — those
    // reads must never diff as changed. A write, a new file, and a delete
    // all must.
    use super::reload::ReloadSnapshot;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.lua"), "return 1\n").unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    std::fs::write(dir.path().join("data/level.json"), "{}").unwrap();

    let base = ReloadSnapshot::capture(dir.path());
    let again = ReloadSnapshot::capture(dir.path());
    assert!(
        !base.lua_changed(&again) && !base.data_changed(&again),
        "a plain re-read (re-capture) must not diff as changed"
    );

    // A real edit: rewrite main.lua and force the mtime forward so the
    // change is visible even on coarse filesystems.
    std::fs::write(dir.path().join("main.lua"), "return 2\n").unwrap();
    let f = std::fs::File::options()
        .append(true)
        .open(dir.path().join("main.lua"))
        .unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(1))
        .unwrap();
    drop(f);
    let now = ReloadSnapshot::capture(dir.path());
    assert!(base.lua_changed(&now), "an edited lua mtime must diff");
    assert!(!base.data_changed(&now), "data untouched");

    // A new data file (the probe's write_text path) diffs the data side.
    std::fs::write(dir.path().join("data/probe_write.json"), "{}").unwrap();
    let now = ReloadSnapshot::capture(dir.path());
    assert!(base.data_changed(&now), "a new data file must diff");

    // A delete diffs too (the manifest shrinks).
    std::fs::remove_file(dir.path().join("data/level.json")).unwrap();
    let now = ReloadSnapshot::capture(dir.path());
    assert!(base.data_changed(&now), "a deleted data file must diff");
}
