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

#[test]
fn editor_lib_undo_ring_contract() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    lua.load(
        r##"
        local lib = require("editor_lib")
        local lvl = lib.new_level(4, 3, 8, "tileset.png")
        local ring = lib.ring_new(40)

        -- Push records a COPY: mutating the live level after a push must
        -- not leak into the committed state.
        lib.ring_push(ring, lvl)
        lib.tile_set(lvl.layers[1], 0, 0, 7)
        lib.ring_push(ring, lvl)
        assert(lvl.layers[1].tiles[1] == 7, "live level mutated")
        lib.tile_set(lvl.layers[1], 1, 0, 9)
        lib.ring_push(ring, lvl)

        -- Undo walks back: two steps land on the empty boot state, and the
        -- restore is a fresh copy (mutating it must not corrupt the ring).
        local s2 = lib.ring_undo(ring)
        assert(s2.layers[1].tiles[1] == 7 and s2.layers[1].tiles[2] == 0, "undo to state 2")
        s2.layers[1].tiles[1] = 99
        local s1 = lib.ring_undo(ring)
        assert(s1.layers[1].tiles[1] == 0, "undo to the boot state")

        -- The floor: undo at the first committed state is nil.
        assert(lib.ring_undo(ring) == nil, "no undo past the floor")

        -- Redo walks forward again; the restored copies re-apply exactly.
        local r2 = lib.ring_redo(ring)
        assert(r2.layers[1].tiles[1] == 7 and r2.layers[1].tiles[2] == 0, "redo to state 2")
        local r3 = lib.ring_redo(ring)
        assert(r3.layers[1].tiles[1] == 7 and r3.layers[1].tiles[2] == 9, "redo to state 3")
        assert(lib.ring_redo(ring) == nil, "no redo past the head")

        -- A push after undo drops the redo tail: branch, don't replay.
        assert(lib.ring_undo(ring), "step back once")
        lib.tile_set(lvl.layers[2], 2, 1, 4) -- paint the collision layer
        lib.ring_push(ring, lvl)
        assert(lib.ring_redo(ring) == nil, "redo tail dropped by the new branch")
        local back = lib.ring_undo(ring)
        assert(back.layers[2].tiles[lib.tile_index(back.layers[2], 2, 1)] == 0,
          "undo returns to the pre-branch collision layer")
        local fwd = lib.ring_redo(ring)
        assert(fwd.layers[2].tiles[lib.tile_index(fwd.layers[2], 2, 1)] == 4,
          "redo re-applies the branch")

        -- Entities and settings snapshot too (plain data all the way down).
        -- The editor commits AFTER each action, so the mutation-then-commit
        -- order here mirrors a real stroke.
        local ent = lib.add_entity(lvl, "Player", 16, 24, { health = 3 })
        lib.ring_push(ring, lvl) -- commit: entity exists, health 3
        ent.settings.health = 5  -- mutate after the commit...
        ent.x = 99
        lib.ring_push(ring, lvl) -- ...then commit the mutation
        local restored = lib.ring_undo(ring) -- undo the mutation
        assert(#restored.entities == 1, "entity survived the snapshot")
        assert(restored.entities[1].settings.health == 3, "nested settings copied")
        assert(restored.entities[1].x == 16, "entity position copied")

        -- The cap evicts the oldest state, not the newest.
        local tiny = lib.ring_new(2)
        local l2 = lib.new_level(2, 2, 8, "t.png")
        lib.ring_push(tiny, l2) -- floor: empty
        lib.tile_set(l2.layers[1], 0, 0, 1)
        lib.ring_push(tiny, l2) -- floor + 1
        lib.tile_set(l2.layers[1], 1, 0, 2)
        lib.ring_push(tiny, l2) -- cap=2 exceeded: the floor evicts
        assert(#tiny.items == 2, "cap bounds the ring")
        assert(lib.ring_undo(tiny) ~= nil, "one step back exists")
        assert(lib.ring_undo(tiny) == nil, "the evicted floor is gone")
        "##,
    )
    .exec()
    .unwrap();
}

#[test]
fn editor_lib_layer_ops_contract() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    lua.load(
        r##"
        local lib = require("editor_lib")
        local lvl = lib.new_level(6, 4, 8, "tileset.png")

        -- Add: dims + zeroed tiles copied from the level, inserted BEFORE
        -- the collision layer so collision stays last.
        local added = lib.add_layer(lvl, "bg", "tileset.png")
        assert(#lvl.layers == 3, "three layers now")
        assert(lvl.layers[2] == added, "new layer sits above collision")
        assert(lvl.layers[3].name == "collision", "collision stays last")
        assert(#added.tiles == 24, "w*h zeroed tiles")
        assert(added.tilesetName == "tileset.png", "tileset carried")
        assert(added.width == 6 and added.height == 4 and added.tilesize == 8,
          "dims copied from the level")

        -- Name collisions are the caller's problem, but lookups still work.
        assert(lib.layer_by_name(lvl, "bg") == added, "named lookup finds it")

        -- Paint the new layer, then verify visibility gates nothing in the
        -- MODEL (draws gate elsewhere): the flag round-trips.
        lib.tile_set(added, 2, 1, 3)
        assert(lib.layer_visible(added), "missing field reads visible")
        lib.set_layer_visible(added, false)
        assert(not lib.layer_visible(added), "explicit false hides")
        lib.set_layer_visible(added, true)
        assert(lib.layer_visible(added), "explicit true shows")

        -- Reorder: move the bg layer to the front, refuse out-of-range and
        -- no-op moves.
        assert(lib.reorder_layer(lvl, 2, 1), "reorder works")
        assert(lvl.layers[1] == added, "bg moved to front")
        assert(lvl.layers[3].name == "collision", "collision still last")
        assert(lib.reorder_layer(lvl, 1, 1) == false, "same-index refuses")
        assert(lib.reorder_layer(lvl, 0, 2) == false, "from out of range refuses")
        assert(lib.reorder_layer(lvl, 1, 9) == false, "to out of range refuses")

        -- Remove: refusals first (collision, last layer, bad index), then a
        -- real removal that keeps the rest intact.
        local col_idx = 3
        local ok, err = lib.remove_layer(lvl, col_idx)
        assert(not ok and err:find("collision"), "collision removal refuses")
        assert(lib.remove_layer(lvl, 99) == false, "bad index refuses")
        assert(lib.remove_layer(lvl, 2), "bg removal works")
        assert(#lvl.layers == 2, "back to two layers")
        local only = { layers = { { name = "solo", width = 2, height = 2, tilesize = 8, tiles = { 0, 0, 0, 0 } } } }
        local ok2, err2 = lib.remove_layer(only, 1)
        assert(not ok2 and err2:find("last"), "last layer refuses")
        assert(#only.layers == 1, "nothing removed")

        -- Undo integration: a layer add commits, undo restores the level
        -- without it (the editor's actual sequence).
        local ring = lib.ring_new(40)
        lib.ring_push(ring, lvl)
        lib.add_layer(lvl, "layer3", nil)
        lib.ring_push(ring, lvl)
        local before = lib.ring_undo(ring)
        assert(#before.layers == 2, "undo removes the added layer")
        "##,
    )
    .exec()
    .unwrap();
}

#[test]
fn editor_lib_inspector_fields_contract() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    lua.load(
        r##"
        local lib = require("editor_lib")

        -- The registry publishes fields for the palette's types; unknown
        -- types fall back to an empty form.
        assert(#lib.fields_for("Player") >= 3, "Player has a form")
        assert(#lib.fields_for("Coin") >= 2, "Coin has a form")
        assert(#lib.fields_for("Ghost") == 0, "unknown types have no form")

        -- field_value: unset keys resolve to the default (inherited), and
        -- the override flag marks explicit settings.
        local ent = lib.add_entity(lib.new_level(4, 3, 8, nil), "Player", 16, 24)
        local jump = lib.fields_for("Player")[1]
        assert(jump.key == "jump" and jump.default == 240, "the jump field shape")
        local v, override = lib.field_value(ent, jump)
        assert(v == 240 and not override, "unset key reads the class default")
        ent.settings.jump = 300
        local v2, override2 = lib.field_value(ent, jump)
        assert(v2 == 300 and override2, "explicit settings win")

        -- field_step: numbers step and clamp at both ends; a non-number
        -- settings value falls back to the default before stepping.
        assert(lib.field_step(ent, jump, 1) == 310, "+step")
        assert(lib.field_step(ent, jump, -1) == 300, "-step")
        ent.settings.jump = 400
        assert(lib.field_step(ent, jump, 1) == 400, "max clamps")
        ent.settings.jump = 80
        assert(lib.field_step(ent, jump, -1) == 80, "min clamps")
        ent.settings.jump = "bogus"
        assert(lib.field_step(ent, jump, 1) == 250, "bad value falls back to default then steps")

        -- field_step on a synthetic enum: cycles with wraparound, unknown
        -- current values start at the first entry.
        local skin = { key = "skin", kind = "enum", values = { "gold", "gem", "bone" }, default = "gold" }
        assert(lib.field_step(ent, skin, 1) == "gem", "enum +1")
        assert(lib.field_step(ent, skin, 1) == "bone", "enum +1 again")
        assert(lib.field_step(ent, skin, 1) == "gold", "enum wraps")
        assert(lib.field_step(ent, skin, -1) == "bone", "enum wraps backwards")
        ent.settings.skin = "mystery"
        assert(lib.field_step(ent, skin, 1) == "gem", "unknown current starts the cycle")

        -- Bools toggle regardless of direction; reset UN-OVERRIDES (the
        -- key goes nil so the class value shows through again).
        local flip = { key = "flip", kind = "bool", default = false }
        assert(lib.field_step(ent, flip, 1) == true, "nil toggles to true")
        assert(lib.field_step(ent, flip, -1) == false, "true toggles to false")
        ent.settings.jump = 333
        lib.field_reset(ent, jump)
        assert(ent.settings.jump == nil, "reset removes the override key")
        assert(lib.field_value(ent, jump), "value falls back after reset")
        "##,
    )
    .exec()
    .unwrap();
}

#[test]
fn editor_lib_ergonomics_contract() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload(&lua, "editor_lib", impact_src("editor_lib"));
    lua.load(
        r##"
        local lib = require("editor_lib")

        -- resize_level: the overlap preserves (top-left anchored), new
        -- cells zero, every layer resizes, entities clamp into bounds.
        local lvl = lib.new_level(4, 3, 8, nil)
        lib.tile_set(lvl.layers[1], 3, 2, 7)   -- bottom-right cell
        lib.tile_set(lvl.layers[2], 0, 0, 1)   -- collision top-left
        lib.add_entity(lvl, "Player", 30, 22)  -- inside 32x24
        lib.add_entity(lvl, "Coin", 100, 100)  -- outside, must clamp
        assert(lib.resize_level(lvl, 6, 5), "resize works")
        for _, layer in ipairs(lvl.layers) do
          assert(layer.width == 6 and layer.height == 5, "layer dims grow")
          assert(#layer.tiles == 30, "w*h tiles")
        end
        assert(lib.tile_get(lvl.layers[1], 3, 2) == 7, "overlap preserved")
        assert(lib.tile_get(lvl.layers[1], 5, 4) == 0, "new cells zero")
        assert(lib.tile_get(lvl.layers[2], 0, 0) == 1, "collision overlap preserved")
        local player = lvl.entities[1]
        assert(player.x == 30 and player.y == 22, "in-bounds entity untouched")
        local coin = lvl.entities[2]
        assert(coin.x <= 6 * 8 and coin.y <= 5 * 8, "outside entity clamped into bounds")

        -- Shrinking drops the outside cells and keeps the rest.
        assert(lib.resize_level(lvl, 3, 3), "shrink works")
        assert(lib.tile_get(lvl.layers[1], 3, 2) == nil, "dropped cells are out of bounds")
        assert(lib.tile_get(lvl.layers[2], 0, 0) == 1, "kept cells survive")

        -- Refusals: degenerate and huge sizes, non-numbers.
        assert(lib.resize_level(lvl, 0, 5) == false, "zero width refuses")
        assert(lib.resize_level(lvl, 5, 300) == false, "huge height refuses")
        assert(lib.resize_level(lvl, "x", 5) == false, "non-number refuses")
        assert(lvl.layers[1].width == 3, "a refused resize changes nothing")

        -- fill_rect: any corner order, bounds-clamped, counts the writes.
        local layer = lvl.layers[1]
        assert(lib.fill_rect(layer, 0, 0, 2, 1, 4) == 6, "2x3 rect writes 6")
        assert(lib.tile_get(layer, 2, 1) == 4, "corner cell filled")
        assert(lib.fill_rect(layer, 2, 1, 0, 0, 9) == 6, "reversed corners work")
        assert(lib.tile_get(layer, 0, 0) == 9, "overwrite wins")
        assert(lib.fill_rect(layer, 0, 0, 99, 99, 1) == 9, "clamped to the layer")
        assert(lib.fill_rect(layer, 0, 0, 1, 0, 0) == 2, "id 0 erases")

        -- collision_edges: the open-edge bitmask with the world edge open.
        local col = lib.new_level(4, 4, 8, nil).layers[2]
        -- A 2x2 solid block at (1,1)-(2,2) inside a 4x4 layer.
        for y = 1, 2 do
          for x = 1, 2 do
            lib.tile_set(col, x, y, 1)
          end
        end
        -- Interior corner of the block (1,1): open north + west.
        assert(lib.collision_edges(col, 1, 1) == 1 + 8, "N+W open")
        -- (2,1): open north + east.
        assert(lib.collision_edges(col, 2, 1) == 1 + 2, "N+E open")
        -- Interior cell (nothing around it in the block? none exists) -
        -- a fully surrounded cell would be 0.
        lib.tile_set(col, 1, 2, 0) -- carve (1,2) empty
        assert(lib.collision_edges(col, 1, 1) == 1 + 4 + 8, "south opens under the carve")
        assert(lib.collision_edges(col, 1, 2) == nil, "empty cell has no edges")
        -- A cell at the layer boundary: outside counts open (all four here:
        -- N/S/W from the world edge, E from the empty neighbor).
        lib.tile_set(col, 0, 0, 1)
        assert(lib.collision_edges(col, 0, 0) == 1 + 2 + 4 + 8, "world edges count open")
        "##,
    )
    .exec()
    .unwrap();
}
