//! core/api/gfx/palette/tests.rs
//!
//! The color parser (hex strings, integers, dense-array rules), the switch
//! state machine (define / use / reset / clear), the read-back surface
//! (active / names / colors), and the Lua-catchable error paths. The registry
//! is a thread-local, so every test thread starts from the Pico-8 defaults —
//! no cross-test bleed.
//!
//! Window-only behavior (the texture re-bake hook, the _draw refusal through
//! a real DrawScope) is covered by the example's USAGI_PALETTE_SMOKE probe,
//! per the sprite-shader precedent.

use super::*;
use mlua::Lua;

fn bind() -> (Lua, LuaTable) {
    let lua = Lua::new();
    let gfx = lua.create_table().unwrap();
    crate::core::api::install_wrap_helper(&lua).unwrap();
    register_palette(&lua, &gfx).unwrap();
    (lua, gfx)
}

fn call<R: FromLuaMulti>(gfx: &LuaTable, name: &str, args: impl IntoLuaMulti) -> R {
    let f: LuaFunction = gfx.get(name).unwrap();
    f.call(args).unwrap()
}

fn err_of(gfx: &LuaTable, name: &str, args: impl IntoLuaMulti) -> String {
    let f: LuaFunction = gfx.get(name).unwrap();
    match f.call::<LuaValue>(args) {
        Ok(_) => panic!("{name} should have raised"),
        Err(e) => format!("{e}"),
    }
}

#[test]
fn parse_color_forms() {
    let lua = Lua::new();
    let red = parse_color(lua.load("0xff004d").eval().unwrap()).unwrap();
    assert_eq!(red, Color::new(255, 0, 77, 255));
    let white = parse_color(lua.load("0xffffff").eval().unwrap()).unwrap();
    assert_eq!(white, Color::new(255, 255, 255, 255));
    let zero = parse_color(lua.load("0").eval().unwrap()).unwrap();
    assert_eq!(zero, Color::new(0, 0, 0, 255));
    for form in ["'#ff004d'", "'#FF004D'"] {
        let c = parse_color(lua.load(form).eval().unwrap()).unwrap();
        assert_eq!((c.r, c.g, c.b), (255, 0, 77), "{form}");
    }
    // The #rgb shorthand expands (f -> ff).
    let c = parse_color(lua.load("'#f04'").eval().unwrap()).unwrap();
    assert_eq!(c, Color::new(255, 0, 68, 255));
    // Alpha always lands opaque.
    assert_eq!(
        parse_color(lua.load("0x000000").eval().unwrap()).unwrap().a,
        255
    );
}

#[test]
fn parse_color_rejects() {
    let lua = Lua::new();
    for form in [
        "-1",
        "0x1000000",
        "'ff004d'",
        "'#ff00'",
        "'#ff004'",
        "'zzzzzz'",
        "'#'",
        "true",
        "{}",
    ] {
        assert!(
            parse_color(lua.load(form).eval().unwrap()).is_err(),
            "{form} must be rejected"
        );
    }
}

#[test]
fn parse_colors_dense_array_rules() {
    let lua = Lua::new();
    let ok = parse_colors(
        &lua.load("{0xff004d, '#f04', 0x000000}")
            .eval::<LuaTable>()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ok.len(), 3);
    assert_eq!(ok[0], Color::new(255, 0, 77, 255));
    // A gap shifts every later slot — rejected, not silently accepted.
    for bad in ["{}", "{[1]=0xff004d, [3]=0xff004d}", "{x = 1}"] {
        assert!(
            parse_colors(&lua.load(bad).eval::<LuaTable>().unwrap()).is_err(),
            "{bad} must be rejected"
        );
    }
}

#[test]
fn define_use_reset_state_machine() {
    let (lua, gfx) = bind();
    // Defaults: boot palette active, no themes, active name nil.
    let active: Option<String> = call(&gfx, "palette_active", ());
    assert_eq!(active, None);

    // A theme switch re-points every slot 1:1: pico8 slot 9 is #ff004d; the
    // theme puts #00e436 there, and draw-time lookups follow.
    call::<()>(
        &gfx,
        "palette_define",
        (
            "night".to_owned(),
            lua.load(night_colors()).eval::<LuaTable>().unwrap(),
        ),
    );
    call::<()>(&gfx, "palette_use", "night".to_owned());
    let active: String = call(&gfx, "palette_active", ());
    assert_eq!(active, "night");
    let c = crate::core::palette::color(9);
    assert_eq!((c.r, c.g, c.b), night_slot9());
    // Slot 0 stays true white (the identity tint) under any theme.
    let w = crate::core::palette::color(0);
    assert_eq!((w.r, w.g, w.b), (255, 255, 255));

    // Reset restores the boot palette (Pico-8 on a headless thread).
    call::<()>(&gfx, "palette_reset", ());
    let active: Option<String> = call(&gfx, "palette_active", ());
    assert_eq!(active, None);
    let c = crate::core::palette::color(9);
    assert_eq!((c.r, c.g, c.b), (255, 0, 77));

    // Re-defining a name replaces its palette (and a later use takes it).
    call::<()>(
        &gfx,
        "palette_define",
        (
            "night".to_owned(),
            lua.load("{0x111111}").eval::<LuaTable>().unwrap(),
        ),
    );
    let colors: Vec<String> = call(&gfx, "palette_colors", "night".to_owned());
    assert_eq!(colors, vec!["#111111".to_owned()]);
    call::<()>(&gfx, "palette_use", "night".to_owned());
    let c = crate::core::palette::color(1);
    assert_eq!((c.r, c.g, c.b), (0x11, 0x11, 0x11));
}

#[test]
fn readback_surface() {
    let (lua, gfx) = bind();
    call::<()>(
        &gfx,
        "palette_define",
        (
            "b".to_owned(),
            lua.load("{0x000000}").eval::<LuaTable>().unwrap(),
        ),
    );
    call::<()>(
        &gfx,
        "palette_define",
        (
            "a".to_owned(),
            lua.load("{0xffffff, 0xff004d}").eval::<LuaTable>().unwrap(),
        ),
    );
    // Names come back sorted, regardless of define order.
    let names: Vec<String> = call(&gfx, "palette_names", ());
    assert_eq!(names, vec!["a".to_owned(), "b".to_owned()]);
    // colors() with no arg reads the ACTIVE palette; nil active = base.
    let base: Vec<String> = call(&gfx, "palette_colors", LuaNil);
    assert_eq!(base.len(), 16, "pico-8 boot palette has 16 slots");
    assert_eq!(base[8], "#ff004d".to_owned(), "pico-8 slot 9");
    call::<()>(&gfx, "palette_use", "a".to_owned());
    let active: Vec<String> = call(&gfx, "palette_colors", LuaNil);
    assert_eq!(active, vec!["#ffffff".to_owned(), "#ff004d".to_owned()]);
    let by_name: Vec<String> = call(&gfx, "palette_colors", "b".to_owned());
    assert_eq!(by_name, vec!["#000000".to_owned()]);
}

#[test]
fn error_paths_are_lua_catchable() {
    let (lua, gfx) = bind();
    // Empty / blank names.
    let msg = err_of(
        &gfx,
        "palette_define",
        ("".to_owned(), lua.load("{0}").eval::<LuaTable>().unwrap()),
    );
    assert!(msg.contains("non-empty"), "{msg}");
    // Unknown palette.
    let msg = err_of(&gfx, "palette_use", "ghost".to_owned());
    assert!(msg.contains("unknown palette \"ghost\""), "{msg}");
    // Unknown read-back.
    let msg = err_of(&gfx, "palette_colors", "ghost".to_owned());
    assert!(msg.contains("unknown palette \"ghost\""), "{msg}");
    // Bad colors surface as errors, not half-registries.
    let msg = err_of(
        &gfx,
        "palette_define",
        (
            "bad".to_owned(),
            lua.load("{'#zzzzzz'}").eval::<LuaTable>().unwrap(),
        ),
    );
    assert!(msg.contains("valid hex"), "{msg}");
    let names: Vec<String> = call(&gfx, "palette_names", ());
    assert!(
        !names.contains(&"bad".to_owned()),
        "failed define must not register"
    );
    // Wrong arity trips wrap's validator.
    let msg = err_of(&gfx, "palette_use", LuaNil);
    assert!(msg.contains("bad argument"), "{msg}");
}

#[test]
fn clear_registry_returns_to_base() {
    let (lua, gfx) = bind();
    call::<()>(
        &gfx,
        "palette_define",
        (
            "day".to_owned(),
            lua.load("{0xabcdef}").eval::<LuaTable>().unwrap(),
        ),
    );
    call::<()>(&gfx, "palette_use", "day".to_owned());
    palette::clear_registry();
    let names: Vec<String> = call(&gfx, "palette_names", ());
    assert!(names.is_empty());
    let active: Option<String> = call(&gfx, "palette_active", ());
    assert_eq!(active, None);
    let c = crate::core::palette::color(9);
    assert_eq!((c.r, c.g, c.b), (255, 0, 77), "draw lookups return to base");
}

#[test]
fn base_pin_survives_a_theme() {
    // palette_reset goes to the BASE palette even while a theme is active —
    // the boot palette is the one art was authored against. Each test runs
    // on its own thread, so the thread-local base pin is this test's own.
    let (lua, gfx) = bind();
    palette::set_base(Palette::from_colors(vec![
        Color::new(1, 2, 3, 255),
        Color::new(9, 8, 7, 255),
    ]));
    call::<()>(
        &gfx,
        "palette_define",
        (
            "day".to_owned(),
            lua.load("{0xabcdef, 0x123456}").eval::<LuaTable>().unwrap(),
        ),
    );
    call::<()>(&gfx, "palette_use", "day".to_owned());
    call::<()>(&gfx, "palette_reset", ());
    let c = crate::core::palette::color(2);
    assert_eq!(
        (c.r, c.g, c.b),
        (9, 8, 7),
        "reset lands on the base palette"
    );
}

/// 16-color night theme: same shape as the boot palette, cool-slot recolored.
fn night_colors() -> &'static str {
    "{0x0d0d1a, 0x1a1a3e, 0x2d2b55, 0x00604e, 0x4a3b2a, 0x3a3a4a, 0x8a8a99, 0xd8d8e8,
      0x00e436, 0xb8641e, 0xc9b800, 0x00a05a, 0x1e7ab8, 0x6f5f8a, 0xc95c9e, 0xd8a08a}"
}

fn night_slot9() -> (u8, u8, u8) {
    (0x00, 0xe4, 0x36)
}
