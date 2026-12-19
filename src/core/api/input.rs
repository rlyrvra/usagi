//! core/api/input.rs (v1.2)
//!
//! Persistent `input.*` registration and the shared cells behind it. The
//! session samples raylib once per frame into `InputBridge.state`; the Lua
//! closures read that snapshot, so one registration covers `_init`, `_update`,
//! and `_draw`. Cursor-visibility requests are deferred to frame start, where
//! `&mut RaylibHandle` is free of the texture-mode borrow.

use crate::core::input::InputState;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Shared cells bridging the Lua `input.*` closures to raylib state. `Cell`
/// suffices because Lua is single-threaded and the values are `Copy`.
/// `pub(crate)` so the session can sample/apply; the fields it touches are
/// `pub(crate)`, the rest stay private to the closures below.
pub(crate) struct InputBridge {
    /// Latest input snapshot, refreshed at the top of every frame.
    pub(crate) state: Rc<Cell<InputState>>,
    /// Last visibility the user requested; `input.mouse_visible` reads it even
    /// before the session has applied it to raylib.
    cursor_visible: Rc<Cell<bool>>,
    /// Set by `input.set_mouse_visible(v)`, consumed by the session at frame
    /// start. Deferring keeps the closure free of `&mut RaylibHandle`.
    pub(crate) pending_cursor: Rc<Cell<Option<bool>>>,
    /// Set by `input.rumble(strength, duration)`, consumed by the session at
    /// frame start (same deferral as `pending_cursor`: the closure has no
    /// `&mut RaylibHandle`). Concurrent calls stack by taking the max
    /// remaining duration with the latest strength.
    pub(crate) pending_rumble: Rc<Cell<Option<(f32, f32)>>>,
}

impl InputBridge {
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::new(Cell::new(InputState::default())),
            cursor_visible: Rc::new(Cell::new(true)),
            pending_cursor: Rc::new(Cell::new(None)),
            pending_rumble: Rc::new(Cell::new(None)),
        }
    }
}

/// Rumble is an enrichment, not a capability contract: platforms without a
/// vibration story return `false` instead of raising (the documented
/// deviation from the error-on-unsupported discipline).
pub(crate) fn rumble_supported() -> bool {
    #[cfg(any(target_os = "emscripten", target_os = "android", target_os = "macos"))]
    {
        false
    }
    #[cfg(not(any(target_os = "emscripten", target_os = "android", target_os = "macos")))]
    {
        true
    }
}

/// Installs the full `input.*` surface once at session startup. Closures read
/// from / write to the shared cells, so they are callable from every callback
/// without per-frame `lua.scope` rewiring.
pub(crate) fn register_input_api(lua: &Lua, bridge: &InputBridge) -> LuaResult<()> {
    let input: LuaTable = lua.globals().get("input")?;

    let s = Rc::clone(&bridge.state);
    let pressed = lua.create_function(move |_, action: u32| Ok(s.get().action_pressed(action)))?;
    input.set("pressed", wrap(lua, pressed, "input.pressed", &["number"])?)?;

    let s = Rc::clone(&bridge.state);
    let held = lua.create_function(move |_, action: u32| Ok(s.get().action_down(action)))?;
    input.set("held", wrap(lua, held, "input.held", &["number"])?)?;

    let s = Rc::clone(&bridge.state);
    let released =
        lua.create_function(move |_, action: u32| Ok(s.get().action_released(action)))?;
    input.set(
        "released",
        wrap(lua, released, "input.released", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mapping_for = lua.create_function(move |_, action: u32| {
        Ok(s.get().mapping_for(action).map(str::to_string))
    })?;
    input.set(
        "mapping_for",
        wrap(lua, mapping_for, "input.mapping_for", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let last_source = lua.create_function(move |_, ()| Ok(s.get().last_source().as_str()))?;
    input.set(
        "last_source",
        wrap(lua, last_source, "input.last_source", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse = lua.create_function(move |_, ()| Ok(s.get().mouse_position()))?;
    input.set("mouse", wrap(lua, mouse, "input.mouse", &[])?)?;

    let s = Rc::clone(&bridge.state);
    let mouse_over = lua.create_function(move |_, ()| Ok(s.get().mouse_over()))?;
    input.set(
        "mouse_over",
        wrap(lua, mouse_over, "input.mouse_over", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_held =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_down(button)))?;
    input.set(
        "mouse_held",
        wrap(lua, mouse_held, "input.mouse_held", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_pressed =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_pressed(button)))?;
    input.set(
        "mouse_pressed",
        wrap(lua, mouse_pressed, "input.mouse_pressed", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_released =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_released(button)))?;
    input.set(
        "mouse_released",
        wrap(lua, mouse_released, "input.mouse_released", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_scroll = lua.create_function(move |_, ()| Ok(s.get().mouse_scroll()))?;
    input.set(
        "mouse_scroll",
        wrap(lua, mouse_scroll, "input.mouse_scroll", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let key_held = lua.create_function(move |_, key: u32| Ok(s.get().key_held(key)))?;
    input.set(
        "key_held",
        wrap(lua, key_held, "input.key_held", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let key_pressed = lua.create_function(move |_, key: u32| Ok(s.get().key_pressed(key)))?;
    input.set(
        "key_pressed",
        wrap(lua, key_pressed, "input.key_pressed", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let key_released = lua.create_function(move |_, key: u32| Ok(s.get().key_released(key)))?;
    input.set(
        "key_released",
        wrap(lua, key_released, "input.key_released", &["number"])?,
    )?;

    let cv = Rc::clone(&bridge.cursor_visible);
    // input.rumble(strength, duration) -> boolean. Enhancement-only: false
    // on unsupported platforms / no gamepad / zero duration, never an error.
    let s = Rc::clone(&bridge.state);
    let pr = Rc::clone(&bridge.pending_rumble);
    let rumble = lua.create_function(move |_, (strength, duration): (f32, f32)| {
        if !rumble_supported() {
            return Ok(false);
        }
        let strength = strength.clamp(0.0, 1.0);
        if duration <= 0.0 {
            return Ok(false);
        }
        if s.get().last_pad().is_none() {
            return Ok(false); // no gamepad ever seen
        }
        // Concurrent calls take the max remaining duration, latest strength.
        let combined = match pr.get() {
            Some((_, old_dur)) if old_dur > duration => (strength, old_dur),
            _ => (strength, duration),
        };
        pr.set(Some(combined));
        Ok(true)
    })?;
    input.set(
        "rumble",
        wrap(lua, rumble, "input.rumble", &["number", "number"])?,
    )?;

    // input.rumble_stop() -> boolean: cancels a pending rumble; the applied
    // zero-duration zero-strength call also stops a vibration raylib is
    // still playing.
    let pr = Rc::clone(&bridge.pending_rumble);
    let rumble_stop = lua.create_function(move |_, ()| {
        pr.set(Some((0.0, 0.0)));
        Ok(true)
    })?;
    input.set(
        "rumble_stop",
        wrap(lua, rumble_stop, "input.rumble_stop", &[])?,
    )?;

    let pc = Rc::clone(&bridge.pending_cursor);
    let set_visible = lua.create_function(move |_, visible: bool| {
        cv.set(visible);
        pc.set(Some(visible));
        Ok(())
    })?;
    input.set(
        "set_mouse_visible",
        wrap(lua, set_visible, "input.set_mouse_visible", &["boolean"])?,
    )?;

    let cv = Rc::clone(&bridge.cursor_visible);
    let is_visible = lua.create_function(move |_, ()| Ok(cv.get()))?;
    input.set(
        "mouse_visible",
        wrap(lua, is_visible, "input.mouse_visible", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch_count = lua.create_function(move |_, ()| Ok(s.get().touch_count()))?;
    input.set(
        "touch_count",
        wrap(lua, touch_count, "input.touch_count", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch = lua.create_function(move |_, idx: u32| {
        Ok(match s.get().touch_position(idx) {
            Some((x, y)) => (Some(x), Some(y)),
            None => (None, None),
        })
    })?;
    input.set("touch", wrap(lua, touch, "input.touch", &["number"])?)?;

    let s = Rc::clone(&bridge.state);
    let touch_held = lua.create_function(move |_, idx: u32| Ok(s.get().touch_held(idx)))?;
    input.set(
        "touch_held",
        wrap(lua, touch_held, "input.touch_held", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch_pressed = lua.create_function(move |_, idx: u32| Ok(s.get().touch_pressed(idx)))?;
    input.set(
        "touch_pressed",
        wrap(lua, touch_pressed, "input.touch_pressed", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch_released = lua.create_function(move |_, idx: u32| Ok(s.get().touch_released(idx)))?;
    input.set(
        "touch_released",
        wrap(lua, touch_released, "input.touch_released", &["number"])?,
    )?;

    Ok(())
}
