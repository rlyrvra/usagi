//! core/api/tests/setup.rs (v2.0)
//!
//! What `setup_api` installs: the global tables and their constants, the dev
//! flag, palette/action constant integrity, the platform string, and the
//! `debug` library on an unsafe VM. 7 tests, moved verbatim from
//! core/api/tests.rs.

use crate::core::api::{current_platform, setup_api};
use crate::core::config::{DEFAULT_SPRITE_SIZE, Resolution};
use crate::core::input::is_valid_action;
use crate::core::palette::color;
use mlua::prelude::*;

#[test]
fn setup_installs_expected_globals() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let gfx: LuaTable = lua.globals().get("gfx").unwrap();
    let input: LuaTable = lua.globals().get("input").unwrap();
    let sfx: LuaTable = lua.globals().get("sfx").unwrap();
    let music: LuaTable = lua.globals().get("music").unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    assert_eq!(gfx.get::<i32>("COLOR_TRUE_WHITE").unwrap(), 0);
    assert_eq!(gfx.get::<i32>("COLOR_BLACK").unwrap(), 1);
    assert_eq!(gfx.get::<i32>("COLOR_WHITE").unwrap(), 8);
    assert_eq!(gfx.get::<i32>("COLOR_RED").unwrap(), 9);
    assert_eq!(gfx.get::<i32>("COLOR_PEACH").unwrap(), 16);
    // Input constants just need to be present; values are action IDs.
    assert!(input.get::<u32>("LEFT").is_ok());
    assert!(input.get::<u32>("BTN1").is_ok());
    assert!(input.get::<u32>("BTN2").is_ok());
    assert!(input.get::<u32>("BTN3").is_ok());
    assert!(input.get::<u32>("BTN4").is_ok());
    assert!(input.get::<u32>("BTN5").is_ok());
    assert!(input.get::<u32>("BTN6").is_ok());
    assert!(input.get::<u32>("MOUSE_LEFT").is_ok());
    assert!(input.get::<u32>("MOUSE_RIGHT").is_ok());
    assert!(input.get::<u32>("MOUSE_MIDDLE").is_ok());
    // sfx and music are registered but empty of fields at
    // static-setup time — their per-frame closures live in the
    // session loop.
    assert!(sfx.get::<LuaValue>("play").unwrap().is_nil());
    assert!(music.get::<LuaValue>("play").unwrap().is_nil());
    assert!(music.get::<LuaValue>("loop").unwrap().is_nil());
    assert!(music.get::<LuaValue>("stop").unwrap().is_nil());
    assert_eq!(usagi.get::<f32>("GAME_W").unwrap(), Resolution::DEFAULT.w);
    assert_eq!(usagi.get::<f32>("GAME_H").unwrap(), Resolution::DEFAULT.h);
    assert_eq!(
        usagi.get::<i32>("SPRITE_SIZE").unwrap(),
        DEFAULT_SPRITE_SIZE
    );
    assert_eq!(usagi.get::<f64>("elapsed").unwrap(), 0.0);
}

#[test]
fn is_dev_reflects_setup_arg() {
    let lua = Lua::new();
    setup_api(&lua, true).unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    assert!(usagi.get::<bool>("IS_DEV").unwrap());
    assert!(!usagi.get::<bool>("IS_RELEASE").unwrap());
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    assert!(!usagi.get::<bool>("IS_DEV").unwrap());
    assert!(usagi.get::<bool>("IS_RELEASE").unwrap());
}

/// Every `gfx.COLOR_*` constant must map to a real palette entry.
/// Guards against adding a new color constant without teaching
/// `palette::color`, which would silently render as magenta.
#[test]
fn every_gfx_color_maps_to_a_distinct_palette_entry() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let gfx: LuaTable = lua.globals().get("gfx").unwrap();
    let magenta = color(i32::MAX); // known sentinel color
    let mut indices: Vec<i32> = Vec::new();
    for pair in gfx.pairs::<String, i32>() {
        let (name, idx) = pair.unwrap();
        if !name.starts_with("COLOR_") {
            continue;
        }
        let c = color(idx);
        assert!(
            (c.r, c.g, c.b) != (magenta.r, magenta.g, magenta.b),
            "{name}={idx} falls through to the magenta sentinel in palette::color",
        );
        indices.push(idx);
    }
    assert!(
        indices.len() >= 16,
        "expected at least 16 COLOR_* constants, got {}",
        indices.len()
    );
    let mut sorted = indices.clone();
    sorted.sort();
    let unique = sorted.len();
    sorted.dedup();
    assert_eq!(
        unique,
        sorted.len(),
        "duplicate COLOR_* indices in setup_api"
    );
}

/// Every `input.*` constant must map to a valid action in
/// `crate::input`. Guards against adding a new input action to
/// `setup_api` without extending `BINDINGS`, which would make
/// `input.held(input.X)` always return false. `MOUSE_*`, `SOURCE_*`,
/// and `KEY_*` constants are skipped here because they're not
/// action IDs (KEY_* are raw raylib keycodes, MOUSE_* are mouse
/// button enum values, SOURCE_* are strings).
#[test]
fn every_input_constant_is_a_valid_action() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let input: LuaTable = lua.globals().get("input").unwrap();
    let mut checked = 0;
    for pair in input.pairs::<String, mlua::Value>() {
        let (name, value) = pair.unwrap();
        if name.starts_with("MOUSE_") || name.starts_with("SOURCE_") || name.starts_with("KEY_")
        {
            continue;
        }
        let code: u32 = mlua::FromLua::from_lua(value, &lua).unwrap_or_else(|e| {
            panic!("input.{name} should be a u32 action id but was not: {e}")
        });
        assert!(
            is_valid_action(code),
            "input.{name} = {code} is not a valid action",
        );
        checked += 1;
    }
    assert!(
        checked >= 10,
        "expected at least 10 input.* actions, got {checked}"
    );
}

#[test]
fn platform_is_one_of_the_known_values() {
    // The set is a stable contract for games doing
    // `usagi.PLATFORM == "web"` checks. Unknown is allowed for
    // builds on uncovered targets (BSDs etc.) but should never
    // come up on the four shipped export targets.
    let p = current_platform();
    assert!(
        matches!(p, "web" | "macos" | "linux" | "windows" | "unknown"),
        "unexpected platform: {p}",
    );
}

#[test]
fn setup_exposes_platform_on_usagi_table() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    let p: String = usagi.get("PLATFORM").unwrap();
    assert_eq!(p, current_platform());
}

#[test]
fn debug_library_is_available_on_unsafe_lua() {
    // session/config/save_inspector build their Lua via `unsafe_new`
    // so user code can call `debug.getinfo` / `debug.traceback` for
    // logging and third-party debuggers. Lock that in.
    let lua = unsafe { Lua::unsafe_new() };
    setup_api(&lua, false).unwrap();
    // Bind to a local rather than `return debug.getinfo(...)`: the bare form
    // is a tail call, and LuaJIT drops the caller frame before entering the
    // C callee, leaving level 1 with no Lua frame to report (nil). Lua 5.4+
    // retains the tail-called caller's CallInfo, so it worked there.
    let info: LuaTable = lua
        .load("local t = debug.getinfo(1, 'l'); return t")
        .eval()
        .expect("debug.getinfo should be callable");
    assert!(info.get::<i64>("currentline").is_ok());
    let trace: String = lua
        .load("return debug.traceback('hi')")
        .eval()
        .expect("debug.traceback should be callable");
    assert!(trace.contains("hi"));
}