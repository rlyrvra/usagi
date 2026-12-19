//! core/api/tests/spatial.rs (v1.0)
//!
//! Headless coverage for the `spatial` broad phase. Same harness family:
//! bare VM, assert Lua-visible state, plus a loose time budget for the
//! bulk path (the plan's "10k insert + 1k query budget assertion").
//!
//! Locked semantics (docs/0003 P1.4):
//! - insert/move/remove bookkeeping stays consistent (count, no ghosts).
//! - query returns a dense, deduped candidate array across cell borders.
//! - circles bucket by their bounding square and return unrefined.
//! - shape errors name the call site.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

#[test]
fn insert_move_remove_bookkeeping() {
    let lua = boot();
    lua.load(
        r#"
        State = { g = spatial.new(32, 32) }
        spatial.insert(State.g, "player", 0, 0, 8, 8)
        spatial.insert(State.g, 42, 100, 100, 16, 16)
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        lua.load("return spatial.count(State.g)")
            .eval::<u32>()
            .unwrap(),
        2
    );
    // Move keeps the id queryable at the new spot.
    lua.load("spatial.move(State.g, 42, 0, 0)").exec().unwrap();
    let ids: Vec<mlua::Value> = lua
        .load("return spatial.query_rect(State.g, { x = 0, y = 0, w = 32, h = 32 })")
        .eval()
        .unwrap();
    assert_eq!(ids.len(), 2, "both bodies near the origin");
    // Remove drops it; move on a removed id errors naming it.
    lua.load("spatial.remove(State.g, 42)").exec().unwrap();
    assert_eq!(
        lua.load("return spatial.count(State.g)")
            .eval::<u32>()
            .unwrap(),
        1
    );
    let err = lua
        .load("spatial.move(State.g, 42, 0, 0)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown id 42"), "got: {err}");
    // remove is nil-safe for unknown ids.
    lua.load("spatial.remove(State.g, 'ghost')").exec().unwrap();
}

#[test]
fn query_dedupes_bodies_spanning_cells() {
    let lua = boot();
    lua.load(
        r#"
        State = { g = spatial.new(16, 16) }
        -- A 40x40 body spans at least 2x2 cells at cell size 16.
        spatial.insert(State.g, "big", 0, 0, 40, 40)
        "#,
    )
    .exec()
    .unwrap();
    let ids: Vec<mlua::Value> = lua
        .load("return spatial.query_rect(State.g, { x = 0, y = 0, w = 40, h = 40 })")
        .eval()
        .unwrap();
    assert_eq!(ids.len(), 1, "the spanning body appears exactly once");
    assert!(matches!(ids[0], mlua::Value::String(_)));
}

#[test]
fn query_rect_and_circle_candidates() {
    let lua = boot();
    lua.load(
        r#"
        State = { g = spatial.new(32, 32) }
        spatial.insert(State.g, "near", 10, 10, 8, 8)
        spatial.insert(State.g, "far", 200, 200, 8, 8)
        spatial.insert_circle(State.g, "orb", 40, 40, 6)
        State.r1 = spatial.query_rect(State.g, { x = 0, y = 0, w = 64, h = 64 })
        State.r2 = spatial.query_circle(State.g, { x = 40, y = 40, r = 2 })
        State.r3 = spatial.query_circle(State.g, { x = 40, y = 40, r = 10 })
        State.r4 = spatial.query_circle(State.g, { x = 200, y = 200, r = 4 })
        "#,
    )
    .exec()
    .unwrap();
    let r1: Vec<mlua::Value> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("r1")
        .unwrap();
    assert_eq!(r1.len(), 2, "near (rect overlap) + orb (AABB broad phase)");
    let r2: Vec<mlua::Value> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("r2")
        .unwrap();
    assert_eq!(r2.len(), 1, "a tight circle reaches only the orb's cell");
    // Broad phase, not distance culling: a wide circle covers the cell
    // near lives in and returns it unrefined — refine in the caller.
    let r3: Vec<mlua::Value> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("r3")
        .unwrap();
    assert_eq!(r3.len(), 2, "a wide circle returns cell candidates as-is");
    let r4: Vec<mlua::Value> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("r4")
        .unwrap();
    assert_eq!(r4.len(), 1, "far found in the far cell");
}

#[test]
fn negative_coordinates_hash_consistently() {
    let lua = boot();
    lua.load(
        r#"
        State = { g = spatial.new(32, 32) }
        spatial.insert(State.g, "west", -40, -40, 8, 8)
        spatial.move(State.g, "west", -40, -40)
        State.found = spatial.query_rect(State.g, { x = -48, y = -48, w = 32, h = 32 })
        "#,
    )
    .exec()
    .unwrap();
    let found: Vec<mlua::Value> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("found")
        .unwrap();
    assert_eq!(found.len(), 1, "negative cells round-trip through move");
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("spatial.new(0, 32)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("cell sizes must be > 0"), "got: {err}");
    let err = lua
        .load("spatial.insert(spatial.new(32, 32), nil, 0, 0, 1, 1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("a non-nil id"), "got: {err}");
    let err = lua
        .load("spatial.query_rect(spatial.new(8, 8), { x = 0, y = 0, w = 4 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("numeric 'h'"), "got: {err}");
}

#[test]
fn bulk_insert_and_query_budget() {
    let lua = boot();
    // Loose wall-clock cap: 10k inserts + 1k queries must finish well
    // inside a frame-budget order of magnitude (the plan's budget
    // assertion; CI jitter tolerated at 5 s).
    let started = std::time::Instant::now();
    lua.load(
        r#"
        State = { g = spatial.new(32, 32) }
        for i = 1, 10000 do
          local x = (i * 37) % 2000
          local y = (i * 91) % 2000
          spatial.insert(State.g, i, x, y, 8, 8)
        end
        State.total = 0
        for q = 1, 1000 do
          local x = (q * 53) % 2000
          local y = (q * 29) % 2000
          local ids = spatial.query_rect(State.g, { x = x, y = y, w = 32, h = 32 })
          State.total = State.total + #ids
        end
        "#,
    )
    .exec()
    .unwrap();
    let elapsed = started.elapsed();
    assert!(
        elapsed.as_secs_f64() < 5.0,
        "10k inserts + 1k queries took {elapsed:?}"
    );
    assert_eq!(
        lua.load("return spatial.count(State.g)")
            .eval::<u32>()
            .unwrap(),
        10000
    );
    let total: u32 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("total")
        .unwrap();
    assert!(total > 0, "queries returned candidates");
}

#[test]
fn grids_are_plain_data_surviving_reload() {
    let lua = boot();
    lua.load(
        r#"
        State = State or {}
        if not State.g then
          State.g = spatial.new(16, 16)
          spatial.insert(State.g, "keep", 8, 8, 8, 8)
        end
        "#,
    )
    .exec()
    .unwrap();
    // "Reload": re-run the game chunk. The grid survives in State; the
    // guard does not rebuild it.
    lua.load(
        r#"
        State = State or {}
        if not State.g then
          State.g = spatial.new(16, 16)
          spatial.insert(State.g, "keep", 8, 8, 8, 8)
        end
        "#,
    )
    .exec()
    .unwrap();
    let found: Vec<mlua::Value> = lua
        .load("return spatial.query_rect(State.g, { x = 0, y = 0, w = 16, h = 16 })")
        .eval()
        .unwrap();
    assert_eq!(found.len(), 1, "the pre-reload body is still queryable");
}
