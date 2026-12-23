//! core/api/tests/editor_lib.rs
//!
//! The native editor attempt (docs/0108): the level-model helpers compile
//! through the engine's own Lua, and the editor file compiles as one chunk
//! against the shim-free surface. The model contract runs headlessly —
//! Weltmeister-shaped new_level, tile bounds, entity add/move/remove with
//! CENTER coords, and the point-in-entity test. Window-only bits (mouse
//! tooling, camera pan, draws) ride the editor run.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn preload(lua: &Lua, name: &str, src: String) {
    let module: LuaTable = lua
        .load(src)
        .set_name(format!("examples/impactjs/{name}.lua"))
        .eval()
        .expect("the module compiles and evaluates as one chunk");
    let package: LuaTable = lua.globals().get("package").unwrap();
    let preload_tbl: LuaTable = package.get("preload").unwrap();
    preload_tbl
        .set(
            name,
            lua.create_function(move |_, ()| Ok(module.clone()))
                .unwrap(),
        )
        .unwrap();
}

fn impact_src(name: &str) -> String {
    std::fs::read_to_string(format!(
        concat!(env!("CARGO_MANIFEST_DIR"), "/examples/impactjs/{}.lua"),
        name
    ))
    .expect("the editor sources are in the repo")
}

#[test]
fn editor_compiles_as_chunks() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    // The editor references gfx/input/usagi only inside callbacks, so the
    // chunk compiles against the static surface.
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    let _editor: LuaValue = lua
        .load(impact_src("editor"))
        .set_name("examples/impactjs/editor.lua")
        .eval()
        .expect("the editor compiles as one chunk");
}

#[test]
fn editor_lib_model_contract() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    lua.load(
        r##"
        local lib = require("editor_lib")

        -- A blank level: two layers, dense 1..n tile arrays, zeroed.
        local level = lib.new_level(8, 6, 8, "tileset.png")
        assert(#level.layers == 2, "tiles + collision layers")
        assert(#level.layers[1].tiles == 48, "w*h zeroed tiles")
        assert(level.layers[1].tilesetName == "tileset.png", "tileset recorded")
        assert(level.layers[2].name == "collision", "collision layer named")

        -- Tile bounds: in-bounds writes read back, out-of-bounds refuse.
        local tiles = level.layers[1]
        assert(lib.tile_set(tiles, 3, 4, 5), "in-bounds set")
        assert(lib.tile_get(tiles, 3, 4) == 5, "tile round-trips")
        assert(lib.tile_set(tiles, 8, 0, 1) == false, "x out of bounds refuses")
        assert(lib.tile_set(tiles, 0, -1, 1) == false, "y out of bounds refuses")
        assert(lib.tile_get(tiles, 99, 99) == nil, "out-of-bounds read is nil")

        -- Entities: center coords, add/move/remove, point test.
        local ent = lib.add_entity(level, "Player", 20, 30)
        assert(ent.x == 20 and ent.y == 30, "center coords stored")
        local box = { lib.entity_box(ent) }
        assert(box[1] == 14 and box[2] == 23 and box[3] == 26 and box[4] == 37,
          "Player box is 12x14 around the center")
        assert(lib.entity_at(level, 15, 24) == ent, "point inside hits")
        assert(lib.entity_at(level, 10, 10) == nil, "point outside misses")
        lib.move_entity(ent, 40, 50)
        assert(ent.x == 40 and ent.y == 50, "move re-centers")
        assert(lib.remove_entity(level, ent), "remove by reference")
        assert(lib.remove_entity(level, ent) == false, "double remove refuses")

        -- Unknown types box nil (the editor draws a marker instead).
        local ghost = lib.add_entity(level, "Ghost", 5, 5)
        assert(lib.entity_box(ghost) == nil, "unknown type has no box")

        -- Layer lookup by name.
        assert(lib.layer_by_name(level, "collision") == level.layers[2], "named lookup")
        assert(lib.layer_by_name(level, "nope") == nil, "missing layer nil")
        "##,
    )
    .exec()
    .unwrap();
}
