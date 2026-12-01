//! session/tests.rs (v1.5)
//!
//! Headless only: initial window scale, the GC-constant guards, and `_config()`
//! resolution including the frontmatter dimension seed. 16 tests (15 under
//! luajit); the quit-flag test lives in `core/api/usagi/tests.rs`.
//!
//! `read_config` and `Config` still arrive through the parent glob;
//! `initial_window_scale` / `seed_dimensions` import from `helpers` (14b) and
//! `setup_api` from `core::api` directly (14e), since the registration helpers
//! left `mod.rs`.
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
    assert!(!config.pixel_perfect);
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
    assert!(
        !config.pixel_perfect,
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
