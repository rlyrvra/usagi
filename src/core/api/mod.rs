//! core/api/mod.rs (v3.6)
//!
//! Static Lua API: installs the `gfx`, `input`, `sfx`, `music`, `usagi`, and
//! `util` tables with their constants. Persistent registrations live in the
//! sibling domain modules; the gfx family lands there in Phase 13c/13d.
//!
//! Invariants:
//! - `wrap` validates arguments in Lua so a bad call raises a Lua error that
//!   unwinds through Lua/C frames only. Returning `Err` from a typed Rust
//!   callback re-raises via `lua_error` across Rust frames, which aborts on
//!   Windows MSVC. `fallible` does the same for `(value, err_message)` returns.
//! - `types.len()` must equal the raw closure's arity. A short list lets nil
//!   reach mlua's converter and trip that same abort path.
//! - String parameters take `LuaString` + `to_string_lossy`, never `String`.
//! - `install_wrap_helper` runs before any registration; `setup_api` calls it.

use crate::core::config::{DEFAULT_SPRITE_SIZE, Resolution};
use crate::core::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_BTN5, ACTION_BTN6, ACTION_DOWN,
    ACTION_LEFT, ACTION_RIGHT, ACTION_START, ACTION_UP, KEY_TABLE, MAX_TOUCHES, MOUSE_LEFT,
    MOUSE_MIDDLE, MOUSE_RIGHT,
};
pub use crate::core::lua::{install_wrap_helper, record_err, wrap};
use mlua::prelude::*;

pub mod audio;
pub mod camera;
pub mod data;
pub mod effect;
pub mod gfx;
pub mod input;
pub mod music;
pub mod sfx;
pub mod shader;
pub mod slab;
pub mod usagi;
pub mod usagi_console;

pub use data::register_data_api;
pub use shader::register_shader_api;

/// Build target exposed as `usagi.PLATFORM`. Mirrors the export targets;
/// anything else (BSDs, exotic Unixes) reports "unknown" rather than
/// masquerading as Linux.
pub fn current_platform() -> &'static str {
    if cfg!(target_os = "emscripten") {
        "web"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "unknown"
    }
}

/// Installs the Lua-facing globals and their constants. Function members that
/// need frame-local state are registered by the session loop instead.
pub fn setup_api(lua: &Lua, dev: bool) -> LuaResult<()> {
    install_wrap_helper(lua)?;
    let gfx = lua.create_table()?;
    // Color slots are 1-based, matching `gfx.spr` and Lua arrays. Slot 0 is
    // COLOR_TRUE_WHITE: pure (255,255,255) regardless of the active palette,
    // and the identity tint for the `*_ex` draws (Pico-8's COLOR_WHITE is
    // 255,241,232 and shifts sprite colors slightly).
    gfx.set("COLOR_TRUE_WHITE", 0)?;
    gfx.set("COLOR_BLACK", 1)?;
    gfx.set("COLOR_DARK_BLUE", 2)?;
    gfx.set("COLOR_DARK_PURPLE", 3)?;
    gfx.set("COLOR_DARK_GREEN", 4)?;
    gfx.set("COLOR_BROWN", 5)?;
    gfx.set("COLOR_DARK_GRAY", 6)?;
    gfx.set("COLOR_LIGHT_GRAY", 7)?;
    gfx.set("COLOR_WHITE", 8)?;
    gfx.set("COLOR_RED", 9)?;
    gfx.set("COLOR_ORANGE", 10)?;
    gfx.set("COLOR_YELLOW", 11)?;
    gfx.set("COLOR_GREEN", 12)?;
    gfx.set("COLOR_BLUE", 13)?;
    gfx.set("COLOR_INDIGO", 14)?;
    gfx.set("COLOR_PINK", 15)?;
    gfx.set("COLOR_PEACH", 16)?;
    lua.globals().set("gfx", gfx)?;

    let input = lua.create_table()?;
    input.set("LEFT", ACTION_LEFT)?;
    input.set("RIGHT", ACTION_RIGHT)?;
    input.set("UP", ACTION_UP)?;
    input.set("DOWN", ACTION_DOWN)?;
    input.set("BTN1", ACTION_BTN1)?;
    input.set("BTN2", ACTION_BTN2)?;
    input.set("BTN3", ACTION_BTN3)?;
    input.set("BTN4", ACTION_BTN4)?;
    input.set("BTN5", ACTION_BTN5)?;
    input.set("BTN6", ACTION_BTN6)?;
    input.set("START", ACTION_START)?;
    input.set("MOUSE_LEFT", MOUSE_LEFT)?;
    input.set("MOUSE_RIGHT", MOUSE_RIGHT)?;
    input.set("MOUSE_MIDDLE", MOUSE_MIDDLE)?;
    input.set("MAX_TOUCHES", MAX_TOUCHES as i32)?;
    // Direct keyboard constants: the escape hatch that bypasses keymap and
    // gamepad. See `KEY_TABLE` in `crate::input`.
    for (name, key) in KEY_TABLE {
        input.set(*name, *key as i32 as u32)?;
    }
    input.set(
        "SOURCE_KEYBOARD",
        crate::core::input::InputSource::Keyboard.as_str(),
    )?;
    input.set(
        "SOURCE_GAMEPAD",
        crate::core::input::InputSource::Gamepad.as_str(),
    )?;
    lua.globals().set("input", input)?;

    let sfx = lua.create_table()?;
    lua.globals().set("sfx", sfx)?;
    let music = lua.create_table()?;
    lua.globals().set("music", music)?;

    // `usagi` holds engine-level info, not the per-domain APIs.
    let usagi = lua.create_table()?;
    // Seeded with engine defaults so headless callers see sane values; the
    // session rewrites them from the resolved config before `_init`.
    usagi.set("GAME_W", Resolution::DEFAULT.w)?;
    usagi.set("GAME_H", Resolution::DEFAULT.h)?;
    usagi.set("SPRITE_SIZE", DEFAULT_SPRITE_SIZE)?;
    usagi.set("PLATFORM", current_platform())?;
    usagi.set("IS_DEV", dev)?;
    usagi.set("IS_RELEASE", !dev)?;
    // Wall-clock seconds since session start. Updated per frame; does not
    // reset on F5.
    usagi.set("elapsed", 0.0_f64)?;
    // Stubbed here; the session replaces it once the user font is loaded.
    usagi.set(
        "measure_text",
        lua.create_function(|_, _s: LuaString| Ok((0i32, 0i32)))?,
    )?;
    // Pure-Lua pretty-printer, kept in runtime/ so it can be forked or
    // overridden at the script level. Returns the function directly.
    let dump_fn: LuaFunction = lua
        .load(include_str!("../../../runtime/usagi.lua"))
        .set_name("usagi/usagi.lua")
        .eval()?;
    usagi.set("dump", dump_fn)?;
    lua.globals().set("usagi", usagi)?;

    // Pure-Lua stdlib, loaded here so it reaches user callbacks and headless
    // callers alike. Source lives in runtime/util.lua for forkability.
    let util_src = include_str!("../../../runtime/util.lua");
    let util_table: LuaTable = lua.load(util_src).set_name("usagi/util.lua").eval()?;
    lua.globals().set("util", util_table)?;

    // The engine-shipped ECS (docs/0107, supersedes the 0002 boundary that
    // kept entity frameworks out of the engine): evolved.lua v1.13.0
    // (upstream file, unmodified — its embedded __LICENSE is the MIT text)
    // as the sanctioned `evolved` global. Pull-based: games spawn entities,
    // attach fragments, and run systems via evolved.execute; the engine does
    // not tick it (no __usagi_tick registration — the ECS world belongs to
    // the game loop, like timer/tween callbacks belong to the game's code).
    let evolved_table: LuaTable = lua
        .load(include_str!("../../../runtime/evolved.lua"))
        .set_name("usagi/evolved.lua")
        .eval()?;
    lua.globals().set("evolved", evolved_table)?;

    // Subsystem tick seam (runtime/tick.lua): the engine-owned dispatcher
    // that runs engine-shipped Lua subsystems' tickers before `_update`.
    // Internal, not game-facing — documented in README_DEV, absent from the
    // README cheatsheet and from meta stubs. Wired before the subsystems so
    // their eval-time self-registration finds it.
    let tick_table: LuaTable = lua
        .load(include_str!("../../../runtime/tick.lua"))
        .set_name("usagi/tick.lua")
        .eval()?;
    lua.globals().set("__usagi_tick", tick_table)?;

    // Engine-shipped Lua subsystems, in tick order: the seam runs their
    // tickers in wiring order (timer first; tween, anim follow as they
    // land — docs/0003 G2). Each module self-registers into
    // `__usagi_tick.order` at eval time, so entries never duplicate (runtime
    // files do not re-run on live reload) and F5 rebuilds them with the VM.
    let timer_table: LuaTable = lua
        .load(include_str!("../../../runtime/timer.lua"))
        .set_name("usagi/timer.lua")
        .eval()?;
    lua.globals().set("timer", timer_table)?;
    let tween_table: LuaTable = lua
        .load(include_str!("../../../runtime/tween.lua"))
        .set_name("usagi/tween.lua")
        .eval()?;
    lua.globals().set("tween", tween_table)?;
    let anim_table: LuaTable = lua
        .load(include_str!("../../../runtime/anim.lua"))
        .set_name("usagi/anim.lua")
        .eval()?;
    lua.globals().set("anim", anim_table)?;

    // Physics (docs/0003 P2.5) auto-ticks on the seam and registers right
    // after anim: the seam order is timer -> tween -> anim -> physics ->
    // camera, so the camera follows the freshly moved bodies. It only
    // touches the spatial global when the game calls physics.new, by which
    // point setup_api finished.
    let physics_table: LuaTable = lua
        .load(include_str!("../../../runtime/physics.lua"))
        .set_name("usagi/physics.lua")
        .eval()?;
    lua.globals().set("physics", physics_table)?;

    // Camera (P2.1, hybrid): runtime/camera.lua defines the public surface
    // (follow/bounds/deadzone, tick seam registration); the engine half
    // (api/camera.rs) hangs the native_* closures off the same table. Eval
    // must precede the registration; both run inside setup_api so headless
    // callers and the F5 rebuild see the identical surface. Ticks after
    // physics: follow reads the bodies' new positions.
    let camera_table: LuaTable = lua
        .load(include_str!("../../../runtime/camera.lua"))
        .set_name("usagi/camera.lua")
        .eval()?;
    lua.globals().set("camera", camera_table.clone())?;
    camera::register(lua, &camera_table)?;

    // Pull-based subsystems (no tick registration): plain data structures
    // and helpers games call on demand. rng and tile sit next to spatial
    // (docs/0003 P2.8 / P2.6).
    let spatial_table: LuaTable = lua
        .load(include_str!("../../../runtime/spatial.lua"))
        .set_name("usagi/spatial.lua")
        .eval()?;
    lua.globals().set("spatial", spatial_table)?;
    let rng_table: LuaTable = lua
        .load(include_str!("../../../runtime/rng.lua"))
        .set_name("usagi/rng.lua")
        .eval()?;
    lua.globals().set("rng", rng_table)?;
    let tile_table: LuaTable = lua
        .load(include_str!("../../../runtime/tile.lua"))
        .set_name("usagi/tile.lua")
        .eval()?;
    lua.globals().set("tile", tile_table)?;
    let nav_table: LuaTable = lua
        .load(include_str!("../../../runtime/nav.lua"))
        .set_name("usagi/nav.lua")
        .eval()?;
    lua.globals().set("nav", nav_table)?;
    let draw_table: LuaTable = lua
        .load(include_str!("../../../runtime/draw.lua"))
        .set_name("usagi/draw.lua")
        .eval()?;
    lua.globals().set("draw", draw_table)?;
    let preload_table: LuaTable = lua
        .load(include_str!("../../../runtime/preload.lua"))
        .set_name("usagi/preload.lua")
        .eval()?;
    lua.globals().set("preload", preload_table)?;
    let i18n_table: LuaTable = lua
        .load(include_str!("../../../runtime/i18n.lua"))
        .set_name("usagi/i18n.lua")
        .eval()?;
    lua.globals().set("i18n", i18n_table)?;

    // Slab (docs/0108 E2.7): the vendored immediate-mode GUI + its love
    // backend. Registers package.preload entries (`slab` and friends) and
    // the `love` global (runtime/slab_bridge.lua). Draw-free at boot —
    // headless callers and the contract test boot it with no GL context.
    slab::register_slab(lua)?;
    Ok(())
}

#[cfg(test)]
mod tests;
