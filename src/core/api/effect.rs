//! core/api/effect.rs (v1.1)
//!
//! `effect.hitstop` / `screen_shake` / `flash` / `slow_mo` / `stop` against the
//! session's shared `Rc<RefCell<Effects>>`, so writes from `_init`, `_update`,
//! or `_draw` all land in the same per-frame state. Stacking rules (longest
//! duration, latest magnitude) live in `core::effect`.

use crate::core::effect::{Effects, TransitionKind};
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register_effect_api(lua: &Lua, effects: &Rc<RefCell<Effects>>) -> LuaResult<()> {
    let effect = lua.create_table()?;

    let e = Rc::clone(effects);
    let hitstop = lua.create_function(move |_, time: f32| {
        e.borrow_mut().hitstop(time);
        Ok(())
    })?;
    effect.set(
        "hitstop",
        wrap(lua, hitstop, "effect.hitstop", &["number"])?,
    )?;

    let e = Rc::clone(effects);
    let screen_shake = lua.create_function(move |_, (time, intensity): (f32, f32)| {
        e.borrow_mut().screen_shake(time, intensity);
        Ok(())
    })?;
    effect.set(
        "screen_shake",
        wrap(
            lua,
            screen_shake,
            "effect.screen_shake",
            &["number", "number"],
        )?,
    )?;

    let e = Rc::clone(effects);
    let flash = lua.create_function(move |_, (time, color_index): (f32, i32)| {
        e.borrow_mut().flash(time, color_index);
        Ok(())
    })?;
    effect.set(
        "flash",
        wrap(lua, flash, "effect.flash", &["number", "number"])?,
    )?;

    let e = Rc::clone(effects);
    let slow_mo = lua.create_function(move |_, (time, scale): (f32, f32)| {
        e.borrow_mut().slow_mo(time, scale);
        Ok(())
    })?;
    effect.set(
        "slow_mo",
        wrap(lua, slow_mo, "effect.slow_mo", &["number", "number"])?,
    )?;

    let e = Rc::clone(effects);
    let stop = lua.create_function(move |_, ()| {
        e.borrow_mut().reset();
        Ok(())
    })?;
    effect.set("stop", wrap(lua, stop, "effect.stop", &[])?)?;

    let e = Rc::clone(effects);
    // transition(seconds, kind, color?, opts?) — the color and opts
    // arguments ride the wrap helper's trailing `...` like the shape
    // family's optional alpha.
    let transition = lua.create_function(
        move |_, (seconds, kind, color, opts): (f32, LuaString, Option<i64>, Option<LuaTable>)| {
            let kind =
                TransitionKind::parse(&kind.to_string_lossy()).map_err(mlua::Error::external)?;
            if !seconds.is_finite() || seconds <= 0.0 {
                return Err(mlua::Error::external(format!(
                    "effect.transition: seconds must be a number > 0, got {seconds}"
                )));
            }
            // Slot 0 = COLOR_TRUE_WHITE (the flash convention's identity tint).
            let color_index = color.map(|c| c as i32).unwrap_or(0);
            let (mut hold, mut iris) = (0.0_f32, None);
            if let Some(opts) = opts {
                if let Ok(v) = opts.get::<Option<f32>>("hold") {
                    match v {
                        Some(h) if h.is_finite() && h >= 0.0 => hold = h,
                        Some(h) => {
                            return Err(mlua::Error::external(format!(
                                "effect.transition: opts.hold must be a number >= 0, got {h}"
                            )));
                        }
                        None => {}
                    }
                }
                if let Some(pt) = opts.get::<Option<LuaTable>>("iris")? {
                    let x: f32 = pt.get("x").map_err(|_| {
                        mlua::Error::external("effect.transition: opts.iris needs numeric x")
                    })?;
                    let y: f32 = pt.get("y").map_err(|_| {
                        mlua::Error::external("effect.transition: opts.iris needs numeric y")
                    })?;
                    iris = Some((x, y));
                }
            }
            e.borrow_mut()
                .start_transition(kind, color_index, seconds, hold, iris);
            Ok(())
        },
    )?;
    effect.set(
        "transition",
        wrap(lua, transition, "effect.transition", &["number", "string"])?,
    )?;

    let e = Rc::clone(effects);
    let covered = lua.create_function(move |_, ()| Ok(e.borrow().transition_covered()))?;
    effect.set(
        "transition_covered",
        wrap(lua, covered, "effect.transition_covered", &[])?,
    )?;

    let e = Rc::clone(effects);
    let cancel = lua.create_function(move |_, ()| {
        e.borrow_mut().cancel_transition();
        Ok(())
    })?;
    effect.set(
        "transition_cancel",
        wrap(lua, cancel, "effect.transition_cancel", &[])?,
    )?;

    lua.globals().set("effect", effect)?;
    Ok(())
}
