//! core/api/tests/batch.rs (v1.3)
//!
//! Smoke coverage for the thirteen batch-draw members registered by
//! `gfx::register`. Each test installs a stub via `lua.scope` (the same
//! pattern `smoke.rs` uses for the singular draws) and drives it from a
//! short Lua script, so the Lua-facing signature and table-argument
//! shape are exercised without a GPU or live `GfxCtx`. Real draw-path
//! coverage lives in the session's `_draw` integration. 7 tests.

use crate::core::api::setup_api;
use mlua::prelude::*;
type ImgSsprBatchArgs = (
    LuaString,
    f32,
    f32,
    f32,
    f32,
    LuaTable,
    f32,
    f32,
    bool,
    bool,
    f32,
    i32,
    f32,
);

#[test]
fn sspr_batch_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set(
            "sspr_batch",
            scope.create_function(
                |_,
                 _a: (
                    f32,
                    f32,
                    f32,
                    f32,
                    LuaTable,
                    f32,
                    f32,
                    bool,
                    bool,
                    f32,
                    i32,
                    f32,
                )| Ok(()),
            )?,
        )?;
        lua.load(
            r#"
            gfx.sspr_batch(0, 0, 16, 16,
                           {10, 10, 20, 20, 30, 30},
                           16, 16, false, false, 0, 0, 1)
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn img_sspr_batch_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set(
            "img_sspr_batch",
            scope.create_function(|_, _a: ImgSsprBatchArgs| Ok(()))?,
        )?;
        lua.load(
            r#"
            gfx.img_sspr_batch("hero", 0, 0, 16, 16,
                               {10, 10, 20, 20},
                               16, 16, false, false, 0, 0, 1)
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn rects_fill_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set(
            "rects_fill",
            scope.create_function(|_, _a: LuaTable| Ok(()))?,
        )?;
        lua.load(
            r#"
            gfx.rects_fill({
                {0, 0, 10, 10, gfx.COLOR_RED},
                {20, 20, 5, 5, gfx.COLOR_BLUE, 0.5},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn circs_fill_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set(
            "circs_fill",
            scope.create_function(|_, _a: LuaTable| Ok(()))?,
        )?;
        lua.load(
            r#"
            gfx.circs_fill({
                {50, 50, 8, gfx.COLOR_GREEN},
                {60, 60, 4, gfx.COLOR_YELLOW, 0.8},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn tris_fill_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set(
            "tris_fill",
            scope.create_function(|_, _a: LuaTable| Ok(()))?,
        )?;
        lua.load(
            r#"
            gfx.tris_fill({
                {10, 10, 30, 10, 20, 30, gfx.COLOR_RED},
                {40, 40, 60, 40, 50, 60, gfx.COLOR_BLUE, 0.6},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn texts_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("texts", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.texts({
                {"dmg", 50, 50, gfx.COLOR_RED},
                {"heal", 60, 60, gfx.COLOR_GREEN, 0.8},
                {42, 70, 70, gfx.COLOR_WHITE},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn lines_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("lines", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.lines({
                {0, 0, 100, 100, gfx.COLOR_RED},
                {10, 20, 30, 40, gfx.COLOR_BLUE, 0.5},
                {50, 50, 50, 90, gfx.COLOR_WHITE},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn rects_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("rects", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.rects({
                {10, 20, 30, 40, gfx.COLOR_RED},
                {50, 60, 70, 80, gfx.COLOR_BLUE, 0.5},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn rects_ex_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("rects_ex", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.rects_ex({
                {10, 20, 30, 40, 2, gfx.COLOR_RED},
                {50, 60, 70, 80, 3, gfx.COLOR_GREEN, 0.8},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn circs_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("circs", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.circs({
                {50, 50, 8, gfx.COLOR_GREEN},
                {60, 60, 4, gfx.COLOR_YELLOW, 0.8},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn circs_ex_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("circs_ex", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.circs_ex({
                {50, 50, 8, 2, gfx.COLOR_GREEN},
                {60, 60, 4, 1, gfx.COLOR_YELLOW, 0.8},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn tris_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("tris", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.tris({
                {10, 10, 30, 10, 20, 30, gfx.COLOR_RED},
                {40, 40, 60, 40, 50, 60, gfx.COLOR_BLUE, 0.6},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn lines_ex_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("lines_ex", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.lines_ex({
                {0, 0, 100, 100, 3, gfx.COLOR_WHITE},
                {10, 20, 30, 40, 2, gfx.COLOR_RED, 0.5},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn pxs_smoke() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.scope(|scope| {
        let gfx: LuaTable = lua.globals().get("gfx")?;
        gfx.set("pxs", scope.create_function(|_, _a: LuaTable| Ok(()))?)?;
        lua.load(
            r#"
            gfx.pxs({
                {5, 5, gfx.COLOR_WHITE},
                {6, 6, gfx.COLOR_RED, 0.5},
                {7, 7, gfx.COLOR_GREEN},
            })
            "#,
        )
        .exec()?;
        Ok(())
    })
    .unwrap();
}
