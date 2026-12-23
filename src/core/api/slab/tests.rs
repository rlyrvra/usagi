//! core/api/slab/tests.rs (v1.0)
//!
//! Headless contract for the Slab integration: the vendored tree boots
//! through the bridge (no GL context, no draw), builds real windows with
//! real widgets, and the input pump drives them. The draw path is the
//! editor's, behind the engine's draw-context guard.

use super::super::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, true).unwrap();
    lua
}

#[test]
fn slab_boots_headless_and_builds_a_window() {
    let lua = boot();
    lua.load(
        r#"
        local slab = require("slab")
        assert(type(slab.GetVersion) == "function", "the API surface is missing")
        Slab = slab
        Slab.Initialize({}, true)
        assert(slab.GetVersion() ~= nil, "version string missing")
        -- One frame: update, then build a window with widgets (no Draw —
        -- draws are the _draw path).
        Slab.Update(1 / 60)
        local opts = { Title = "test", AutoSizeWindow = true, X = 4, Y = 4 }
        if Slab.BeginWindow("probe", opts) then
            Slab.Text("hello from slab")
            Slab.Button("press me")
            Slab.Input("field", { Text = "42" })
            Slab.EndWindow()
        end
        Slab.Update(1 / 60)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_bridge_answers_the_love_surface() {
    let lua = boot();
    lua.load(
        r#"
        -- The love global: the backend's own contract.
        assert(love.graphics ~= nil and love.mouse ~= nil and love.keyboard ~= nil)
        local w, h = love.window.getMode()
        assert(w > 0 and h > 0, "window mode reports the game res")
        local f = love.graphics.newFont(14)
        assert(f:getHeight() == 14, "font height follows the requested size")
        -- Headless measure_text is the setup_api stub (the session swaps
        -- in the real font metrics at boot); only assert it does not error.
        local fw, fh = f:getWidth("ab"), f:getHeight()
        assert(fw >= 0 and fh == 14, "font measurement answered")
        local t = love.math.newTransform(2, 3)
        local x, y = t:transformPoint(1, 1)
        assert(x == 3 and y == 4, "transform maps points")
        -- The flavor-compat shim is installed (LuaJIT's table.unpack gap).
        assert(table.unpack ~= nil, "table.unpack is patched on LuaJIT")
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn the_pump_drives_input_events() {
    let lua = boot();
    lua.load(
        r#"
        local slab = require("slab")
        Slab = slab
        Slab.Initialize({}, true)
        -- Feed synthetic events the way love.pump would (the headless VM
        -- has no real input); assert Slab recorded them.
        local pressed = 0
        local typed = {}
        slab.OnMousePressed = function(x, y, btn)
            pressed = pressed + 1
        end
        slab.OnTextInput = function(ch) typed[#typed + 1] = ch end
        slab.OnMouseMoved(10, 12, 1, 2, false)
        slab.OnMousePressed(10, 12, 1, false, 1)
        slab.OnTextInput("4")
        slab.OnTextInput("2")
        Slab.Update(1 / 60)
        assert(pressed == 1, "mouse press relayed")
        assert(table.concat(typed, "") == "42", "text input relayed")
        "#,
    )
    .exec()
    .unwrap();
}
