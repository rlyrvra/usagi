//! core/api/tests/smoke.rs (v2.0)
//!
//! One end-to-end Lua script exercising the registered API surface against stub
//! implementations, so the whole call surface is checked without a GPU or audio
//! device. 1 test, moved verbatim from core/api/tests.rs.

use crate::core::api::setup_api;
use mlua::prelude::*;

/// A minimal Lua script exercises the registered API surface without
/// erroring. Covers the per-frame scope closures by registering stub
/// implementations of the runtime functions.
#[test]
fn script_can_call_full_api_under_scope() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("clear", scope.create_function(|_, _c: i32| Ok(()))?)?;
        gfx.set(
            "rect",
            scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "rect_fill",
            scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "circ",
            scope.create_function(|_, _a: (f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "circ_fill",
            scope.create_function(|_, _a: (f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "line",
            scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "rect_ex",
            scope.create_function(|_, _a: (f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "circ_ex",
            scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "line_ex",
            scope.create_function(|_, _a: (f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "tri",
            scope.create_function(|_, _a: (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| {
                Ok(())
            })?,
        )?;
        gfx.set(
            "tri_fill",
            scope.create_function(|_, _a: (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| {
                Ok(())
            })?,
        )?;
        gfx.set(
            "text",
            scope.create_function(|_, _a: (LuaValue, f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "text_ex",
            scope.create_function(
                |_, _a: (LuaValue, f32, f32, f32, f32, i32, f32, Option<f32>)| Ok(()),
            )?,
        )?;
        gfx.set(
            "spr",
            scope.create_function(|_, _a: (i32, f32, f32, Option<f32>)| Ok(()))?,
        )?;
        gfx.set(
            "spr_ex",
            scope.create_function(|_, _a: (i32, f32, f32, bool, bool, f32, i32, f32)| Ok(()))?,
        )?;
        gfx.set(
            "sspr",
            scope.create_function(|_, _a: (f32, f32, f32, f32, f32, f32, Option<f32>)| Ok(()))?,
        )?;
        type SsprExArgs = (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
        );
        gfx.set(
            "sspr_ex",
            scope.create_function(|_, _a: SsprExArgs| Ok(()))?,
        )?;
        gfx.set(
            "px",
            scope.create_function(|_, _a: (f32, f32, i32, Option<f32>)| Ok(()))?,
        )?;
        let input: LuaTable = lua.globals().get("input")?;
        input.set("pressed", scope.create_function(|_, _k: u32| Ok(false))?)?;
        input.set("held", scope.create_function(|_, _k: u32| Ok(false))?)?;
        input.set("released", scope.create_function(|_, _k: u32| Ok(false))?)?;
        input.set("mouse", scope.create_function(|_, ()| Ok((0i32, 0i32)))?)?;
        input.set("mouse_held", scope.create_function(|_, _b: u32| Ok(false))?)?;
        input.set(
            "mouse_pressed",
            scope.create_function(|_, _b: u32| Ok(false))?,
        )?;
        input.set(
            "mouse_released",
            scope.create_function(|_, _b: u32| Ok(false))?,
        )?;
        input.set("mouse_scroll", scope.create_function(|_, ()| Ok(0.0f32))?)?;
        input.set("key_held", scope.create_function(|_, _k: u32| Ok(false))?)?;
        input.set("MAX_TOUCHES", 8i32)?;
        input.set("touch_count", scope.create_function(|_, ()| Ok(0u32))?)?;
        input.set(
            "touch",
            scope.create_function(|_, _i: u32| Ok((None::<i32>, None::<i32>)))?,
        )?;
        input.set("touch_held", scope.create_function(|_, _i: u32| Ok(false))?)?;
        input.set(
            "touch_pressed",
            scope.create_function(|_, _i: u32| Ok(false))?,
        )?;
        input.set(
            "touch_released",
            scope.create_function(|_, _i: u32| Ok(false))?,
        )?;
        input.set(
            "key_pressed",
            scope.create_function(|_, _k: u32| Ok(false))?,
        )?;
        input.set(
            "key_released",
            scope.create_function(|_, _k: u32| Ok(false))?,
        )?;
        input.set(
            "set_mouse_visible",
            scope.create_function(|_, _v: bool| Ok(()))?,
        )?;
        input.set("mouse_visible", scope.create_function(|_, ()| Ok(true))?)?;
        input.set(
            "mapping_for",
            scope.create_function(|_, _k: u32| Ok(None::<String>))?,
        )?;
        input.set(
            "last_source",
            scope.create_function(|_, ()| Ok("keyboard"))?,
        )?;
        let sfx: LuaTable = lua.globals().get("sfx")?;
        sfx.set("play", scope.create_function(|_, _n: LuaString| Ok(()))?)?;
        sfx.set(
            "play_ex",
            scope.create_function(|_, _a: (LuaString, f32, f32, f32)| Ok(()))?,
        )?;
        let music: LuaTable = lua.globals().get("music")?;
        music.set("play", scope.create_function(|_, _n: LuaString| Ok(()))?)?;
        music.set("loop", scope.create_function(|_, _n: LuaString| Ok(()))?)?;
        music.set("stop", scope.create_function(|_, ()| Ok(()))?)?;
        music.set(
            "play_ex",
            scope.create_function(|_, _a: (LuaString, f32, f32, f32, bool)| Ok(()))?,
        )?;
        music.set(
            "mutate",
            scope.create_function(|_, _a: (f32, f32, f32)| Ok(()))?,
        )?;
        lua.load(
            r#"
            gfx.clear(gfx.COLOR_BLACK)
            gfx.rect(10, 20, 30, 40, gfx.COLOR_RED)
            gfx.rect_fill(10, 20, 30, 40, gfx.COLOR_BLUE)
            gfx.circ(50, 50, 8, gfx.COLOR_GREEN)
            gfx.circ_fill(60, 60, 4, gfx.COLOR_YELLOW)
            gfx.line(0, 0, 100, 100, gfx.COLOR_WHITE)
            gfx.rect_ex(10, 20, 30, 40, 2, gfx.COLOR_RED)
            gfx.circ_ex(50, 50, 8, 2, gfx.COLOR_GREEN)
            gfx.line_ex(0, 0, 100, 100, 3, gfx.COLOR_WHITE)
            gfx.tri(10, 10, 30, 10, 20, 30, gfx.COLOR_RED)
            gfx.tri_fill(10, 10, 30, 10, 20, 30, gfx.COLOR_BLUE)
            gfx.text("hi", 0, 0, gfx.COLOR_WHITE)
            gfx.text_ex("hi", 0, 0, 2, math.pi / 4, gfx.COLOR_WHITE, 1.0)
            gfx.text(10, 4, 4, gfx.COLOR_WHITE)
            gfx.text(false, 4, 4, gfx.COLOR_WHITE)
            gfx.text_ex(10, 0, 0, 2, math.pi / 4, gfx.COLOR_WHITE, 1.0)
            gfx.spr(1, usagi.GAME_W / 2, usagi.GAME_H / 2)
            gfx.spr_ex(1, 0, 0, true, true, math.pi / 2, gfx.COLOR_WHITE, 1.0)
            gfx.sspr(0, 0, 16, 16, 10, 10)
            gfx.sspr_ex(0, 0, 16, 16, 10, 10, 32, 32, true, false, 0, gfx.COLOR_RED, 0.5)
            gfx.px(5, 5, gfx.COLOR_WHITE)
            local mw, mh = usagi.measure_text("hello")
            assert(type(mw) == "number" and type(mh) == "number")
            assert(type(usagi.elapsed) == "number")
            assert(type(input.pressed(input.LEFT)) == "boolean")
            assert(type(input.held(input.BTN1)) == "boolean")
            assert(type(input.released(input.BTN1)) == "boolean")
            assert(type(input.pressed(input.BTN2)) == "boolean")
            assert(type(input.pressed(input.BTN3)) == "boolean")
            assert(type(input.pressed(input.BTN4)) == "boolean")
            assert(type(input.pressed(input.BTN5)) == "boolean")
            assert(type(input.pressed(input.BTN6)) == "boolean")
            local mx, my = input.mouse()
            assert(type(mx) == "number" and type(my) == "number")
            assert(type(input.mouse_held(input.MOUSE_LEFT)) == "boolean")
            assert(type(input.mouse_pressed(input.MOUSE_RIGHT)) == "boolean")
            assert(type(input.mouse_released(input.MOUSE_LEFT)) == "boolean")
            assert(type(input.mouse_scroll()) == "number")
            assert(type(input.key_held(input.KEY_F1)) == "boolean")
            assert(type(input.key_pressed(input.KEY_BACKTICK)) == "boolean")
            assert(type(input.key_released(input.KEY_SPACE)) == "boolean")
            assert(input.MAX_TOUCHES == 8)
            assert(type(input.touch_count()) == "number")
            assert(type(input.touch_held(1)) == "boolean")
            assert(type(input.touch_pressed(input.MAX_TOUCHES)) == "boolean")
            assert(type(input.touch_released(input.MAX_TOUCHES)) == "boolean")
            local tx, ty = input.touch(1)
            assert(tx == nil and ty == nil, "no finger means no position")
            local zx, zy = input.touch(0)
            assert(zx == nil and zy == nil, "1-based API: index 0 is empty")
            input.set_mouse_visible(false)
            input.set_mouse_visible(true)
            assert(type(input.mouse_visible()) == "boolean")
            sfx.play("missing")
            sfx.play_ex("missing", 0.8, 1.2, -0.5)
            music.play("missing")
            music.loop("missing")
            music.stop()
            music.play_ex("missing", 0.7, 1.0, 0.0, true)
            music.mutate(0.5, 1.2, 0.0)
            "#,
        )
        .exec()?;
        Ok(())
    })
    .expect("api smoke script failed");
}
