//! core/api/gfx/sprite_shader/tests.rs
//!
//! The Lua value parser (the same shapes `gfx.shader_uniform` accepts) plus
//! registration smoke: the four closures land on the gfx table and route
//! errors as Lua-catchable strings.

use super::*;
use mlua::Lua;

fn eval(lua: &Lua, chunk: &str) -> LuaValue {
    lua.load(chunk).eval().unwrap()
}

#[test]
fn parse_uniform_shapes() {
    let lua = Lua::new();
    assert!(matches!(
        parse_uniform(&eval(&lua, "0.5")),
        Ok(ShaderValue::Float(f)) if (f - 0.5).abs() < 1e-6
    ));
    // Integer literals land as Float, like the post shader surface.
    assert!(matches!(
        parse_uniform(&eval(&lua, "3")),
        Ok(ShaderValue::Float(f)) if f == 3.0
    ));
    assert!(matches!(
        parse_uniform(&eval(&lua, "{1, 2}")),
        Ok(ShaderValue::Vec2(v)) if v == [1.0, 2.0]
    ));
    assert!(matches!(
        parse_uniform(&eval(&lua, "{1, 2, 3}")),
        Ok(ShaderValue::Vec3(v)) if v == [1.0, 2.0, 3.0]
    ));
    assert!(matches!(
        parse_uniform(&eval(&lua, "{1, 2, 3, 4}")),
        Ok(ShaderValue::Vec4(v)) if v == [1.0, 2.0, 3.0, 4.0]
    ));
    assert!(
        parse_uniform(&eval(&lua, "{1}")).is_err(),
        "1-length errors"
    );
    assert!(parse_uniform(&eval(&lua, "{1, 2, 3, 4, 5}")).is_err());
    assert!(parse_uniform(&eval(&lua, "'str'")).is_err());
}

#[test]
fn the_four_closures_land_on_gfx() {
    let lua = Lua::new();
    let gfx = lua.create_table().unwrap();
    let registry: SharedSpriteShaders = Rc::new(RefCell::new(SpriteShaderRegistry::new()));
    crate::core::api::install_wrap_helper(&lua).unwrap();
    register_sprite_shaders(&lua, &gfx, &registry).unwrap();
    for name in [
        "sprite_shader_load",
        "sprite_shader_set",
        "sprite_shader_uniform",
        "sprite_shader_active",
    ] {
        assert!(
            gfx.get::<LuaFunction>(name).is_ok(),
            "gfx.{name} must be registered"
        );
    }
    // Read-back starts nil.
    let active: Option<String> = gfx
        .get::<LuaFunction>("sprite_shader_active")
        .unwrap()
        .call(())
        .unwrap();
    assert_eq!(active, None);
}

#[test]
fn load_then_set_errors_are_lua_catchable() {
    let lua = Lua::new();
    let gfx = lua.create_table().unwrap();
    let registry: SharedSpriteShaders = Rc::new(RefCell::new(SpriteShaderRegistry::new()));
    crate::core::api::install_wrap_helper(&lua).unwrap();
    register_sprite_shaders(&lua, &gfx, &registry).unwrap();
    let load: LuaFunction = gfx.get("sprite_shader_load").unwrap();
    load.call::<()>("wave".to_string()).unwrap();
    assert_eq!(registry.borrow().pending_len(), 1);
    // set before the drain: the load-first rule, as a catchable error.
    let set: LuaFunction = gfx.get("sprite_shader_set").unwrap();
    let err = set.call::<()>("wave".to_string()).unwrap_err();
    assert!(err.to_string().contains("not loaded yet"), "got: {err}");
    // Empty name at load: validation error.
    assert!(load.call::<()>("".to_string()).is_err());
}

#[test]
fn wrapped_short_uniform_calls_reach_the_binding() {
    // The android-probe v3.0.0 regression, sprite side: on luajit the shared
    // wrap helper rejected the 2-arg (name, value) call against the 3-arity
    // ["any","any","any"] wrap before the raw closure ran. The proof here is
    // the error IDENTITY: with no active shader the binding answers with its
    // own domain error ("no sprite shader is active"), never a wrap
    // "bad argument #3". Same for the 3-arg by-name form without a loaded
    // shader ("no sprite shader 'wave'").
    let lua = Lua::new();
    let gfx = lua.create_table().unwrap();
    let registry: SharedSpriteShaders = Rc::new(RefCell::new(SpriteShaderRegistry::new()));
    crate::core::api::install_wrap_helper(&lua).unwrap();
    register_sprite_shaders(&lua, &gfx, &registry).unwrap();
    lua.globals().set("gfx", gfx.clone()).unwrap();
    let err = lua
        .load("gfx.sprite_shader_uniform('u_time', 0.5)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("no sprite shader is active"),
        "expected the binding's domain error, got: {err}"
    );
    let err = lua
        .load("gfx.sprite_shader_uniform('wave', 'u_time', 0.5)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("no sprite shader 'wave'"),
        "expected the binding's domain error, got: {err}"
    );
}
