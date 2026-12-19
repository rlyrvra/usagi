//! core/api/tests/draw.rs (v1.0)
//!
//! Headless coverage for the `draw` queue. Flush order is asserted by
//! stubbing the gfx call sites (the queue calls the `gfx` table's
//! functions at flush time), so no window is needed. The outside-_draw
//! guard is asserted WITHOUT stubs: the engine's DrawScope guard errors.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

/// Installs recorder stubs on the gfx call sites flush uses; returns the
/// record table name.
fn stub_gfx(lua: &Lua) {
    lua.load(
        r#"
        Record = {}
        local function rec(kind)
          return function(...)
            local args = {...}
            args[0] = kind  -- number keys shift; store kind under 0
            table.insert(Record, args)
          end
        end
        gfx.img = rec("img")
        gfx.spr = rec("spr")
        gfx.rect_fill = rec("rect_fill")
        gfx.circ_fill = rec("circ_fill")
        gfx.text = rec("text")
        "#,
    )
    .exec()
    .unwrap();
}

fn record_kinds(lua: &Lua) -> Vec<String> {
    lua.load(
        r#"
        local out = {}
        for _, args in ipairs(Record) do
          out[#out + 1] = args[0]
        end
        return out
        "#,
    )
    .eval()
    .unwrap()
}

#[test]
fn sort_matrix_layer_z_y_insertion() {
    let lua = boot();
    stub_gfx(&lua);
    lua.load(
        r#"
        draw.layers("floor", "world", "ui")
        -- Insertion order deliberately scrambled against every sort key.
        draw.queue({ text = "ui-last-queued", x = 0, y = 0, layer = "ui" })
        draw.queue({ text = "world-y10", x = 0, y = 10, layer = "world" })
        draw.queue({ text = "floor", x = 0, y = 0, layer = "floor" })
        draw.queue({ text = "world-y20", x = 0, y = 20, layer = "world" })
        draw.queue({ text = "world-z5", x = 0, y = 99, layer = "world", z = 5 })
        draw.queue({ text = "world-y10-again", x = 0, y = 10, layer = "world" })
        draw.flush()
        "#,
    )
    .exec()
    .unwrap();
    let kinds = record_kinds(&lua);
    assert_eq!(kinds.len(), 6);
    // Order: layer (floor < world < ui), then z, then y, then insertion.
    let texts: Vec<String> = lua
        .load(
            r#"
            local out = {}
            for _, args in ipairs(Record) do out[#out + 1] = args[1] end
            return out
            "#,
        )
        .eval()
        .unwrap();
    assert_eq!(
        texts,
        vec![
            "floor",
            "world-y10",       // y 10, queued first
            "world-y10-again", // y 10, queued later (insertion tiebreak)
            "world-y20",       // y 20
            "world-z5",        // z beats y (99)
            "ui-last-queued",
        ]
    );
    // Queue consumed by flush.
    let count: u32 = lua.load("return draw.count()").eval().unwrap();
    assert_eq!(count, 0);
}

#[test]
fn custom_entries_resolve_owner_keys() {
    let lua = boot();
    stub_gfx(&lua);
    lua.load(
        r#"
        draw.layers("world")
        State = { calls = 0 }
        function State.draw_marker(entry)
          State.calls = State.calls + 1
          State.last_tag = entry.tag
        end
        -- owner table given explicitly
        draw.queue({ kind = "custom", key = "draw_marker", owner = State,
                     layer = "world", tag = "explicit" })
        -- owner omitted: the key resolves against the globals (State is one)
        function draw_global_marker(entry)
          State.calls = State.calls + 1
          State.last_tag = entry.tag
        end
        draw.queue({ kind = "custom", key = "draw_global_marker",
                     layer = "world", tag = "global" })
        draw.flush()
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("calls").unwrap(), 2);
    assert_eq!(state.get::<String>("last_tag").unwrap(), "global");
}

#[test]
fn flush_errors_when_custom_key_missing() {
    let lua = boot();
    stub_gfx(&lua);
    lua.load(
        r#"
        draw.layers("world")
        State = {}
        draw.queue({ kind = "custom", key = "draw_missing", owner = State,
                     layer = "world" })
        "#,
    )
    .exec()
    .unwrap();
    let err = lua.load("draw.flush()").exec().unwrap_err().to_string();
    assert!(
        err.contains("custom key 'draw_missing' is nil on the owner table"),
        "got: {err}"
    );
}

#[test]
fn queue_validates_kind_and_layer() {
    let lua = boot();
    lua.load("draw.layers('floor', 'world')").exec().unwrap();
    let err = lua
        .load("draw.queue({ wibble = 1, layer = 'world' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("no kind key"), "got: {err}");
    let err = lua
        .load("draw.queue({ img = 'a', spr = 1, x = 0, y = 0, layer = 'world' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("multiple kind keys"), "got: {err}");
    let err = lua
        .load("draw.queue({ kind = 'blit', layer = 'world' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown kind 'blit'"), "got: {err}");
    let err = lua
        .load("draw.queue({ img = 'a', x = 0, y = 0, layer = 'sky' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown layer 'sky'"), "got: {err}");
    let err = lua
        .load("draw.queue({ img = 'a', x = 0, y = 0 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("needs a 'layer'"), "got: {err}");
    // Single-layer grids default the layer.
    lua.load("draw.layers('only')").exec().unwrap();
    lua.load("draw.queue({ img = 'a', x = 0, y = 0 })")
        .exec()
        .unwrap();
    assert_eq!(lua.load("return draw.count()").eval::<u32>().unwrap(), 1);
}

#[test]
fn clear_drops_all_or_one_layer() {
    let lua = boot();
    stub_gfx(&lua);
    lua.load(
        r#"
        draw.layers('floor', 'ui')
        draw.queue({ text = 'a', x = 0, y = 0, layer = 'floor' })
        draw.queue({ text = 'b', x = 0, y = 0, layer = 'ui' })
        draw.clear('floor')
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(lua.load("return draw.count()").eval::<u32>().unwrap(), 1);
    lua.load("draw.clear()").exec().unwrap();
    assert_eq!(lua.load("return draw.count()").eval::<u32>().unwrap(), 0);
    // Flushing an empty queue draws nothing.
    lua.load("draw.flush()").exec().unwrap();
    assert_eq!(record_kinds(&lua).len(), 0);
}

#[test]
fn flush_outside_draw_hits_the_engine_guard() {
    let lua = boot();
    // No gfx stubs: the real gfx.img errors outside _draw via the
    // DrawScope guard, and flush inherits it.
    lua.load(
        r#"
        draw.layers('world')
        draw.queue({ img = 'a', x = 0, y = 0, layer = 'world' })
        "#,
    )
    .exec()
    .unwrap();
    let err = lua.load("draw.flush()").exec().unwrap_err().to_string();
    assert!(
        err.contains("_draw") || err.contains("draw"),
        "expected the draw-context guard, got: {err}"
    );
}

#[test]
fn layers_required_before_queue_and_redeclare_replaces() {
    let lua = boot();
    let err = lua
        .load("draw.queue({ img = 'a', x = 0, y = 0, layer = 'w' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("draw.layers(...) first"), "got: {err}");
    lua.load("draw.layers('one')").exec().unwrap();
    lua.load("draw.queue({ img = 'a', x = 0, y = 0 })")
        .exec()
        .unwrap();
    // Re-declaring replaces the order (top-level reload does this).
    lua.load("draw.layers('two', 'one')").exec().unwrap();
    let count: u32 = lua.load("return draw.count()").eval().unwrap();
    assert_eq!(count, 1, "re-declaration keeps queued entries");
}
