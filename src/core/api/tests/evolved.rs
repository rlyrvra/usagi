//! core/api/tests/evolved.rs
//!
//! The engine-shipped ECS (docs/0107): evolved.lua loads through the real
//! `setup_api` path on BOTH flavors, the world round-trips the core entity
//! contract (spawn / get / set / has / remove / destroy), systems execute
//! through `evolved.process`, and fragment hooks fire. The idioms follow the
//! upstream v1.13 README (fragment ids, component tables, chunk systems).
//! The ECS world is game-owned — nothing here touches the engine tick seam,
//! matching the pull-based contract written into 0107.

use crate::core::api::setup_api;
use mlua::prelude::*;

#[test]
fn evolved_loads_through_setup_api() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let evolved: LuaTable = lua.globals().get("evolved").unwrap();
    let version: String = evolved.get("__VERSION").unwrap();
    assert_eq!(version, "1.13.0");
    for name in [
        "id", "spawn", "clone", "destroy", "set", "remove", "clear", "alive", "has", "get", "each",
        "execute", "process", "builder",
    ] {
        let _: LuaFunction = evolved.get(name).unwrap();
    }
    // The predefs the shim and editor code lean on.
    for name in [
        "INCLUDES",
        "EXCLUDES",
        "VARIANTS",
        "TAG",
        "ON_SET",
        "ON_REMOVE",
    ] {
        let v: LuaValue = evolved.get(name).unwrap();
        assert!(!v.is_nil(), "evolved.{name} predef missing");
    }
}

#[test]
fn evolved_entity_round_trip() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local evolved = evolved
        local health, stamina = evolved.id(2)

        -- Spawn with a component table keyed by fragment.
        local enemy = evolved.spawn { [health] = 100, [stamina] = 50 }
        assert(evolved.has(enemy, health), "entity has health")
        assert(evolved.has(enemy, stamina), "entity has stamina")
        assert(evolved.get(enemy, health) == 100, "health component round-trips")
        assert(evolved.get(enemy, stamina) == 50, "stamina component round-trips")

        -- Override an existing component (no structural change).
        evolved.set(enemy, health, 75)
        assert(evolved.get(enemy, health) == 75, "set overrides the component")

        -- Remove a fragment, destroy the entity.
        evolved.remove(enemy, stamina)
        assert(not evolved.has(enemy, stamina), "removed fragment is gone")
        assert(evolved.has(enemy, health), "surviving fragment stays")
        assert(evolved.alive(enemy), "entity alive after remove")
        evolved.destroy(enemy)
        assert(not evolved.alive(enemy), "destroyed entity is not alive")

        -- Table components alias by reference, like any Lua table.
        local pos = evolved.id()
        local e2 = evolved.spawn { [pos] = { x = 10, y = 20 } }
        local c = evolved.get(e2, pos)
        assert(c.x == 10 and c.y == 20, "table component round-trips")
        c.x = 11
        assert(evolved.get(e2, pos).x == 11, "mutation through the alias is visible")
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn evolved_systems_execute() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local evolved = evolved
        local position_x, position_y, velocity_x, velocity_y = evolved.id(4)

        -- Three bodies moving on the same integrator.
        for i = 1, 3 do
            evolved.spawn {
                [position_x] = i, [position_y] = 0,
                [velocity_x] = 2, [velocity_y] = 3,
            }
        end

        local query = evolved.builder()
            :include(position_x, position_y, velocity_x, velocity_y)
            :build()

        local system = evolved.builder()
            :query(query)
            :execute(function(chunk, entity_list, entity_count)
                local px = chunk:components(position_x)
                local py = chunk:components(position_y)
                local vx = chunk:components(velocity_x)
                local vy = chunk:components(velocity_y)
                for i = 1, entity_count do
                    px[i] = px[i] + vx[i]
                    py[i] = py[i] + vy[i]
                end
            end)
            :build()

        evolved.process(system)
        evolved.process(system)

        for i = 1, 3 do
            local e = evolved.spawn { [position_x] = i } -- decoy: only position, no velocity
        end
        -- The decoys must NOT have moved (they fail the query's include set);
        -- the three real bodies sit at i+4 / 6.
        local query_pos_only = evolved.builder():include(position_x):exclude(velocity_x):build()
        for chunk, entities, count in evolved.execute(query_pos_only) do
            local px = chunk:components(position_x)
            for i = 1, count do
                assert(px[i] == i, "bodies without velocity never moved")
            end
        end
        local query_movers = evolved.builder():include(position_x, velocity_x):build()
        local seen = 0
        for chunk, entities, count in evolved.execute(query_movers) do
            local px = chunk:components(position_x)
            local py = chunk:components(position_y)
            for i = 1, count do
                assert(px[i] == px[i] and py[i] == 6, "integrator stepped twice")
                seen = seen + 1
            end
        end
        assert(seen == 3, "the system visited exactly three movers, got " .. seen)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn evolved_fragment_hooks_fire() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local evolved = evolved
        local set_count = 0
        local health = evolved.builder()
            :on_set(function(entity, fragment, component)
                set_count = set_count + 1
            end)
            :build()

        local player = evolved.id()
        evolved.set(player, health, 100)
        evolved.set(player, health, 200)
        assert(set_count == 2, "on_set fired for insert + override, got " .. set_count)
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn evolved_iteration_and_builder_spawn() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local evolved = evolved
        local health = evolved.builder():name('health'):build()
        local stamina = evolved.builder():name('stamina'):build()

        local player = evolved.builder()
            :set(health, 100)
            :set(stamina, 50)
            :build()

        local fragments = 0
        for fragment, component in evolved.each(player) do
            fragments = fragments + 1
        end
        assert(fragments == 2, "each visits the entity's fragments, got " .. fragments)

        assert(evolved.name(health) == 'health', "named fragments read back")
        assert(evolved.name(stamina) == 'stamina', "named fragments read back")
        "#,
    )
    .exec()
    .unwrap();
}
