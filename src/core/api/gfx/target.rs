//! core/api/gfx/target.rs (v1.0)
//!
//! The `gfx.target_*` Lua surface (docs/0003 P3.1): named render targets on
//! a session registry (max 8, POINT default, `linear` opt-in).
//!
//! ```lua
//! gfx.target_new("minimap", 64, 64)             -- queued; created next frame
//! gfx.target_begin("minimap")                   -- switches the framebuffer
//! gfx.rect_fill(0, 0, 64, 64, gfx.COLOR_WHITE)  -- draw in TARGET pixels
//! gfx.target_end()                              -- back to the main RT
//! gfx.target_draw("minimap", 4, 4)              -- blit into the current scope
//! gfx.target_size("minimap")                    -- 64, 64
//! gfx.target_px("minimap", 10, 10)              -- slot or nil; GPU->CPU read
//! ```
//!
//! Locked decisions: creation defers (the frame loop owns `&mut rl` - the
//! same discipline as the shader manager's pending loads); begin/end switch
//! with a flush round-trip (raylib's EndTextureMode always restores the
//! DEFAULT framebuffer, so the return path is an explicit re-bind, not
//! nesting); the camera does NOT follow into targets (BeginTextureMode
//! resets the modelview; targets speak their own pixels); clip state is
//! force-ended on a switch (scissor rect is in RT pixels and cannot survive
//! the change); unclosed targets are frame-end reset by the DrawScope drop.

use crate::core::api::wrap;
use crate::core::targets::TargetRegistry;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) type SharedTargets = Rc<RefCell<TargetRegistry>>;

/// Registers the five `target_*` closures onto the gfx table.
pub(crate) fn register_targets(
    lua: &Lua,
    gfx_tbl: &LuaTable,
    targets: &SharedTargets,
) -> LuaResult<()> {
    // gfx.target_new(name, w, h, opts?) - validate + queue.
    let new_targets = Rc::clone(targets);
    let new_fn = lua.create_function(
        move |_,
              (name, w, h, opts): (String, f32, f32, Option<LuaTable>)| {
            let mut linear = false;
            if let Some(opts) = &opts {
                for pair in opts.pairs::<String, String>() {
                    let (k, v) = pair?;
                    if k == "filter" {
                        match v.as_str() {
                            "point" => linear = false,
                            "linear" => linear = true,
                            other => {
                                return Err(mlua::Error::external(format!(
                                    "gfx.target_new: opts.filter must be \"point\" or \"linear\", got '{other}'"
                                )));
                            }
                        }
                    } else {
                        return Err(mlua::Error::external(format!(
                            "gfx.target_new: unknown opt '{k}' (v1 accepts filter only)"
                        )));
                    }
                }
            }
            new_targets
                .borrow_mut()
                .queue_new(&name, w, h, linear)
                .map_err(mlua::Error::external)
        },
    )?;
    gfx_tbl.set(
        "target_new",
        // Tags cover the REQUIRED args only (the wrap contract): opts is a
        // trailing Option, so the 3-arg form gfx.target_new("minimap", 64, 64)
        // must pass the validator - a concrete 4th tag made it mandatory and
        // every opts-less call died with "bad argument #4 (table expected,
        // got nil)" on both flavors (the render_target example was the
        // symptom). Mirrors shader_uniform's all-`any` shape.
        wrap(
            lua,
            new_fn,
            "gfx.target_new",
            &["string", "number", "number"],
        )?,
    )?;

    // gfx.target_begin(name)
    let begin_targets = Rc::clone(targets);
    let begin_fn = lua.create_function(move |_, name: String| {
        let rt = begin_targets
            .borrow()
            .get(&name)
            .ok_or_else(|| {
                mlua::Error::external(format!(
                    "gfx.target_begin: no target '{name}' (created yet? target_new is applied next frame)"
                ))
            })?;
        crate::core::draw_context::target_begin(rt)
    })?;
    gfx_tbl.set(
        "target_begin",
        wrap(lua, begin_fn, "gfx.target_begin", &["string"])?,
    )?;

    // gfx.target_end()
    let end_fn =
        lua.create_function(|_, ()| crate::core::draw_context::target_end().map(|_| ()))?;
    gfx_tbl.set("target_end", wrap(lua, end_fn, "gfx.target_end", &[])?)?;

    // gfx.target_draw(name, x, y, alpha?) - blit into the current scope.
    let draw_targets = Rc::clone(targets);
    let draw_fn = lua.create_function(
        move |_, (name, x, y, alpha): (String, f32, f32, Option<f32>)| {
            let rt = draw_targets.borrow().get(&name).ok_or_else(|| {
                mlua::Error::external(format!("gfx.target_draw: no target '{name}'"))
            })?;
            let tex = unsafe { WeakTexture2D::from_raw(rt.texture) };
            let a = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
            crate::core::draw_context::with_draw(move |d| {
                let w = tex.width as f32;
                let h = tex.height as f32;
                d.draw_texture_pro(
                    &tex,
                    // Negative height: the FBO texture stores its rows
                    // bottom-up, so a positive source rect blits the target
                    // upside-down (the same convention the engine's own
                    // RT-to-window blit uses).
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: w,
                        height: -h,
                    },
                    Rectangle {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    Vector2::new(0.0, 0.0),
                    0.0,
                    Color::new(255, 255, 255, (a * 255.0) as u8),
                );
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "target_draw",
        // alpha is a trailing Option (the doc line above says `alpha?`) - the
        // 3-arg form must pass; a concrete 4th tag made it required.
        wrap(
            lua,
            draw_fn,
            "gfx.target_draw",
            &["string", "number", "number"],
        )?,
    )?;

    // gfx.target_exists(name) - bool. The creation queue applies next
    // frame, so games need a cheap readiness probe before target_begin
    // (the render_target example's first _draw died on the deferral).
    let has_targets = Rc::clone(targets);
    let has_fn = lua.create_function(move |_, name: String| {
        Ok(has_targets.borrow().get(&name).is_some())
    })?;
    gfx_tbl.set(
        "target_exists",
        wrap(lua, has_fn, "gfx.target_exists", &["string"])?,
    )?;

    // gfx.target_size(name) - (w, h); errors name the target set.
    let size_targets = Rc::clone(targets);
    let size_fn = lua.create_function(move |_, name: String| {
        size_targets
            .borrow()
            .size(&name)
            .ok_or_else(|| mlua::Error::external(format!("gfx.target_size: no target '{name}'")))
    })?;
    gfx_tbl.set(
        "target_size",
        wrap(lua, size_fn, "gfx.target_size", &["string"])?,
    )?;

    // gfx.target_px(name, x, y) - GPU->CPU readback (per-call copy; the TTL
    // cache is the recorded follow-up).
    let px_targets = Rc::clone(targets);
    let px_fn = lua.create_function(move |_, (name, x, y): (String, i32, i32)| {
        let rt = px_targets
            .borrow()
            .get(&name)
            .ok_or_else(|| mlua::Error::external(format!("gfx.target_px: no target '{name}'")))?;
        // Flush the batch so the readback sees the frame's draws, then copy.
        unsafe { rlDrawRenderBatchActive() };
        let weak = unsafe { WeakTexture2D::from_raw(rt.texture) };
        let image = weak
            .load_image()
            .map_err(|e| mlua::Error::external(format!("gfx.target_px: readback failed: {e}")))?;
        let data = image.get_image_data();
        // The readback's rows run GL-bottom-up while the draw coordinates are
        // top-down (the same flip Pixels::from_render_texture applies for
        // get_px), so row 0 of the raw image is the target's BOTTOM row.
        let row = image.height - 1 - y;
        if x < 0 || y < 0 || row < 0 || x >= image.width || row >= image.height {
            return Ok((0, 0, 0, 0));
        }
        let idx = row * image.width + x;
        if (idx as usize) >= data.len() {
            return Ok((0, 0, 0, 0));
        }
        let c = data[idx as usize];
        Ok((c.r, c.g, c.b, c.a))
    })?;
    gfx_tbl.set(
        "target_px",
        wrap(lua, px_fn, "gfx.target_px", &["string", "number", "number"])?,
    )?;

    Ok(())
}

unsafe extern "C" {
    fn rlDrawRenderBatchActive();
}
