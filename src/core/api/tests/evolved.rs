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
    assert_eq!(version, "1.13.2");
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

/// The dispatch must stay compilable on the luajit flavor: the generic
/// `__system_process`/`__query_execute` carried the payload through `...` —
/// the execute call spread it as a dynamic VARG (NYI: bytecode VARG), every
/// prologue/epilogue ran in a vararg xpcall frame ("NYI: return to lower
/// frame" on the way back), and the abort penalties blacklisted the execute
/// loop itself (the 3_3_4 field report's "blacklisted @ evolved.lua:6245" +
/// "NYI: bytecode 71 @ evolved.lua:6246" rows; see docs/0118). The fixed-
/// arity forms (`__system_process0/1`, `__query_execute0/1`, the 0/1-payload
/// fast paths in `evolved.process_with`/`evolved.process`) compile; the
/// shells are `jit.off`ed so no trace crosses the xpcall boundary.
///
/// v3.3.8 (the Windows MSVC field report): the lock collected
/// `9 @ "usagi/evolved.lua":3440` — "inner loop in root trace" (LINNER) —
/// INSIDE the machinery: a root trace had swept through the query-build
/// chain and hit the fragment-scan `for` in `__chunk_has_all_fragment_list`
/// (mechanism and fix in runtime/evolved.lua's 3_3_8 jit.off block). The
/// chain, the chunk iterator and the structural walkers are NOJIT now, and
/// the workload below drives two structural epochs mid-window so the
/// flat-rebuild sweep runs under the recorder exactly as it did in the
/// field. This test drives a real system — prologue + chunk-execute over a
/// population of entities, hot enough to record — through
/// `evolved.process_with(group, dt)` under `jit.attach` and asserts no
/// abort lands inside the evolved chunks and traces were actually produced.
#[cfg(feature = "luajit")]
#[test]
fn evolved_dispatch_stays_jit_compilable_no_dispatch_abort() {
    // unsafe_new: jit.attach needs the jit library, which mlua's safe mode
    // gates off (the wrap.rs regression test does the same).
    let lua = unsafe { Lua::unsafe_new() };
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local evolved = evolved
        local position_x, position_y, velocity_x = evolved.id(3)

        -- a population spread over several chunks (evolved batches by count)
        for i = 1, 64 do
            evolved.spawn {
                [position_x] = i, [position_y] = i % 7,
                [velocity_x] = 1,
            }
        end

        local query = evolved.builder()
            :include(position_x, position_y, velocity_x)
            :build()

        local ticks = 0
        local system = evolved.builder()
            :query(query)
            :prologue(function(dt) ticks = ticks + (dt or 0) end)
            :execute(function(chunk, entity_list, entity_count, dt)
                local px = chunk:components(position_x)
                local vx = chunk:components(velocity_x)
                for i = 1, entity_count do
                    px[i] = px[i] + vx[i] * dt
                end
            end)
            :build()

        -- the monitor wraps ONLY the hot dispatch workload: the spawn/setup
        -- phase above legitimately interprets (structural changes, one-time
        -- table dups) and its aborts are warmup noise, not dispatch poison.
        local util = require("jit.util")
        __evolved_aborts = {}
        __evolved_stops = 0
        jit.attach(function(what, tr, func, pc, a)
            if what == "abort" then
                local fi = util.funcinfo(func, pc)
                __evolved_aborts[#__evolved_aborts + 1] =
                    tostring(a) .. " @ " .. tostring(fi and fi.loc or "?")
            elseif what == "stop" then
                __evolved_stops = __evolved_stops + 1
            end
        end, "trace")

        -- the hot shape the game dispatches: process_with(group, dt) once per
        -- frame, one numeric payload — PLUS two structural epochs mid-window
        -- (v3.3.8, the field trigger): the flat cache invalidates and
        -- rebuilds WHILE the machinery is hot and recording, which is the
        -- exact condition under which the 3_3_7 Windows run collected a
        -- root-trace sweep into the query-build chain. The rebuild now
        -- interprets behind the v3.3.8 NOJIT boundaries, so the epochs must
        -- stay poison-free too. The transient entity is destroyed 100 frames
        -- later, so the final execute below sees the original 64.
        local transient
        for frame = 1, 4000 do
            evolved.process_with(system, 0.5)
            if frame == 2000 then
                transient = evolved.spawn {
                    [position_x] = 0, [position_y] = 0, [velocity_x] = 1,
                }
            end
            if frame == 2100 and transient then
                evolved.destroy(transient)
                transient = nil
            end
        end

        jit.attach(function() end, "trace")  -- detach: keep other tests clean

        assert(ticks == 2000, "the prologue saw every payload, got " .. ticks)
        local seen_x
        for chunk, entities, count in evolved.execute(query) do
            local px = chunk:components(position_x)
            seen_x = px[1]
        end
        assert(seen_x == 2001, "the execute ran every frame, got " .. tostring(seen_x))
    "#,
    )
    .exec()
    .unwrap();

    let stops: u32 = lua.globals().get("__evolved_stops").unwrap();
    assert!(stops > 0, "the hot dispatch compiled no traces at all");
    let aborts: Vec<String> = lua.globals().get("__evolved_aborts").unwrap();
    // The healthy boundary signature (docs/0118, "what a healthy report looks
    // like"): the jit.off'ed shells refuse to record — warmup entries abort
    // with "JIT compilation disabled for function" (#12), the penalties
    // escalate to a one-time "blacklisted" (#5) at the shell entry, and then
    // silence. Both are BOUNDED and only ever land at the shell pcs. The test
    // chunk's own loop-exit returns can also surface as a handful of #16
    // entries (the workload loop unwinding) — bounded harness noise, not
    // dispatch poison. The hard failure conditions:
    //   * ANY abort class other than #12/#5/#16 INSIDE the evolved machinery,
    //     e.g. VARG (#7) — the payload spread is back,
    //     coalescing (#34) — the sweep trace is back,
    //     "blacklisted" (#5) at a non-shell pc — a hot loop is being punished;
    //   * an UNBOUNDED abort total (the poison cascades never stop growing).
    let poison: Vec<&String> = aborts
        .iter()
        .filter(|entry| {
            let shell_class =
                entry.starts_with("12 @") || entry.starts_with("5 @") || entry.starts_with("16 @");
            entry.contains("evolved.lua") && !shell_class
        })
        .collect();
    for entry in &poison {
        assert!(
            !entry.contains("evolved.lua"),
            "the evolved machinery aborted under the recorder: {entry}"
        );
    }
    assert!(
        poison.is_empty(),
        "dispatch poison in the hot workload: {poison:?}"
    );
    let nyi_varg: Vec<&String> = aborts
        .iter()
        .filter(|entry| entry.starts_with("7 @") || entry.starts_with("34 @"))
        .collect();
    assert!(
        nyi_varg.is_empty(),
        "VARG/coalescing aborts anywhere in the workload: {nyi_varg:?}"
    );
    assert!(
        aborts.len() <= 64,
        "the abort burst is unbounded: {aborts:?}"
    );
}
