//! core/api/tests/tile.rs (v1.0)
//!
//! Headless coverage for the `tile` subsystem. Same harness family as
//! spatial.rs/tween.rs: bare VM, setup_api, assert Lua-visible state.
//!
//! Locked semantics (docs/0003 P2.6):
//! - Out of bounds reads as SOLID (walls at the edges by default).
//! - from_grid takes one shape: flat row-major, length cols*rows.
//! - query_rect is dense and deduped across tile borders and agrees
//!   with solid_at on the half-open tile rule.
//! - raycast is Amanatides & Woo DDA: start-inside-solid returns
//!   immediately, exact corner crossings check both adjacent tiles
//!   (x-side first), rays leaving the map hit the OOB walls.
//! - Reload survival is intentionally not re-tested here: maps are
//!   plain game state, and the pattern is already locked by
//!   spatial.rs's grids_are_plain_data_surviving_reload.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

#[test]
fn out_of_bounds_reads_solid_and_tiles_toggle() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 4, 4) }
        State.fresh_open = not tile.is_solid(State.m, 0, 0)
        State.walls = tile.is_solid(State.m, -1, 0)
          and tile.is_solid(State.m, 0, -1)
          and tile.is_solid(State.m, 4, 4)
          and tile.is_solid(State.m, 100, 0)
        tile.set_solid(State.m, 1, 2)
        State.set_default = tile.is_solid(State.m, 1, 2)
        tile.set_solid(State.m, 1, 2, false)
        State.cleared = not tile.is_solid(State.m, 1, 2)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(
        state.get::<bool>("fresh_open").unwrap(),
        "fresh map is all open"
    );
    assert!(
        state.get::<bool>("walls").unwrap(),
        "OOB is solid on every side"
    );
    assert!(
        state.get::<bool>("set_default").unwrap(),
        "set_solid defaults true"
    );
    assert!(state.get::<bool>("cleared").unwrap(), "false carves");
}

#[test]
fn solid_at_converts_world_pixels() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 4, 4) }
        tile.set_solid(State.m, 1, 1)
        tile.set_solid(State.m, 2, 2)
        State.center = tile.solid_at(State.m, 8, 8)
        State.before_edge = tile.solid_at(State.m, 7, 12)
        State.half_open = tile.solid_at(State.m, 16, 16)
        State.negative = tile.solid_at(State.m, -1, 5)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(
        state.get::<bool>("center").unwrap(),
        "(8, 8) is tile (1, 1)"
    );
    assert!(
        !state.get::<bool>("before_edge").unwrap(),
        "(7, 12) is tile (0, 1), still open"
    );
    assert!(
        state.get::<bool>("half_open").unwrap(),
        "a point on a gridline belongs to the tile on its positive side"
    );
    assert!(
        state.get::<bool>("negative").unwrap(),
        "negative px floor into the OOB walls"
    );
}

#[test]
fn from_grid_is_flat_row_major() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 4, 2) }
        -- grid[(ty * cols + tx) + 1]: tile (0, 1) -> index 5, (3, 0) -> 4.
        local grid = { false, false, false, true, true, false, false, false }
        tile.from_grid(State.m, grid)
        State.row0_last = tile.is_solid(State.m, 3, 0)
        State.row1_first = tile.is_solid(State.m, 0, 1)
        State.row1_second = tile.is_solid(State.m, 1, 1)
        tile.set_row(State.m, 0, { true, false, true, false })
        State.row_set = tile.is_solid(State.m, 0, 0)
          and not tile.is_solid(State.m, 1, 0)
          and tile.is_solid(State.m, 2, 0)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(state.get::<bool>("row0_last").unwrap(), "(3, 0) landed");
    assert!(state.get::<bool>("row1_first").unwrap(), "(0, 1) landed");
    assert!(
        !state.get::<bool>("row1_second").unwrap(),
        "row-major means (1, 1) is the next INDEX + 1, not the next entry"
    );
    assert!(
        state.get::<bool>("row_set").unwrap(),
        "set_row fills one row"
    );
}

#[test]
fn grid_shapes_validate() {
    let lua = boot();
    let err = lua
        .load("tile.from_grid(tile.new(8, 8, 4, 2), { false, false })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("cols*rows (8) entries"), "got: {err}");
    let err = lua
        .load("tile.from_grid(tile.new(8, 8, 2, 2), { true, false, true, 0 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("non-boolean at index 4"), "got: {err}");
    let err = lua
        .load("tile.set_row(tile.new(8, 8, 4, 4), 0, { true, false })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("cols (4) entries"), "got: {err}");
}

#[test]
fn query_rect_spans_tile_borders_and_dedupes() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 4, 4) }
        tile.set_solid(State.m, 1, 1)
        tile.set_solid(State.m, 2, 2)
        tile.set_solid(State.m, 3, 0)
        -- A 16x16 rect starting inside tile (0, 0) covers tiles 0..2 square.
        State.span = tile.query_rect(State.m, { x = 4, y = 4, w = 16, h = 16 })
        -- A rect exactly covering tile (1, 1): the half-open rule keeps
        -- the tiles it merely touches (at x = 16, y = 16) out.
        State.exact = tile.query_rect(State.m, { x = 8, y = 8, w = 8, h = 8 })
        -- A rect overhanging the map edge: the outside tiles read solid.
        State.overhang = tile.query_rect(State.m, { x = -4, y = 4, w = 8, h = 8 })
        State.empty = tile.query_rect(State.m, { x = 0, y = 0, w = 8, h = 8 })
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let span = state.get::<LuaTable>("span").unwrap();
    assert_eq!(span.raw_len(), 2, "(1, 1) and (2, 2) exactly once each");
    let first = span.get::<LuaTable>(1).unwrap();
    assert_eq!(first.get::<i64>("tx").unwrap(), 1);
    assert_eq!(first.get::<i64>("ty").unwrap(), 1);
    let exact = state.get::<LuaTable>("exact").unwrap();
    assert_eq!(
        exact.raw_len(),
        1,
        "half-open: the touching neighbors stay out"
    );
    let overhang = state.get::<LuaTable>("overhang").unwrap();
    assert_eq!(overhang.raw_len(), 2, "the two OOB tiles are the walls");
    let first = overhang.get::<LuaTable>(1).unwrap();
    assert_eq!(
        first.get::<i64>("tx").unwrap(),
        -1,
        "OOB walls report their tile"
    );
    let empty = state.get::<LuaTable>("empty").unwrap();
    assert_eq!(
        empty.raw_len(),
        0,
        "dense array, not nil, when nothing is solid"
    );
}

#[test]
fn raycast_returns_the_start_tile_when_it_is_solid() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 6, 6) }
        tile.set_solid(State.m, 1, 1)
        State.hit = tile.raycast(State.m, 10, 12, 40, 40)
        State.zero_open = tile.raycast(State.m, 4, 4, 4, 4)
        tile.set_solid(State.m, 0, 0)
        State.zero_solid = tile.raycast(State.m, 4, 4, 4, 4)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let hit = state.get::<LuaTable>("hit").unwrap();
    assert_eq!(
        hit.get::<i64>("tx").unwrap(),
        1,
        "start tile reported immediately"
    );
    assert_eq!(hit.get::<i64>("ty").unwrap(), 1);
    let zero_open: Option<LuaTable> = state.get("zero_open").unwrap();
    assert!(zero_open.is_none(), "zero-length ray in the open misses");
    let zero_solid = state.get::<LuaTable>("zero_solid").unwrap();
    assert_eq!(zero_solid.get::<i64>("tx").unwrap(), 0);
}

#[test]
fn raycast_diagonal_corner_cases() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 6, 6) }
        -- (4, 4) -> (20, 20) crosses the exact corners (8, 8) and (16, 16).
        -- The tie goes to x first, so the order visited is
        -- (1, 0), (1, 1), (2, 1), (2, 2).
        tile.set_solid(State.m, 1, 1)
        State.early = tile.raycast(State.m, 4, 4, 20, 20)
        State.m2 = tile.new(8, 8, 6, 6)
        tile.set_solid(State.m2, 2, 2)
        State.late = tile.raycast(State.m2, 4, 4, 20, 20)
        State.m3 = tile.new(8, 8, 6, 6)
        State.clear = tile.raycast(State.m3, 4, 4, 20, 20)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let early = state.get::<LuaTable>("early").unwrap();
    assert_eq!(
        early.get::<i64>("tx").unwrap(),
        1,
        "first solid on the diagonal"
    );
    assert_eq!(early.get::<i64>("ty").unwrap(), 1);
    let late = state.get::<LuaTable>("late").unwrap();
    assert_eq!(
        late.get::<i64>("tx").unwrap(),
        2,
        "corner ties visit (2, 2) last"
    );
    assert_eq!(late.get::<i64>("ty").unwrap(), 2);
    let clear: Option<LuaTable> = state.get("clear").unwrap();
    assert!(clear.is_none(), "an open diagonal returns nil");
}

#[test]
fn raycast_sweeps_and_edge_walls() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = tile.new(8, 8, 6, 6) }
        tile.set_solid(State.m, 3, 0)
        State.horizontal = tile.raycast(State.m, 2, 4, 30, 4)
        State.m2 = tile.new(8, 8, 6, 6)
        -- A ray aimed at a point inside a solid tile ends there.
        tile.set_solid(State.m2, 2, 2)
        State.into_solid = tile.raycast(State.m2, 12, 12, 16, 16)
        -- A ray leaving the map hits the OOB wall it exits through.
        State.leaves = tile.raycast(State.m, 4, 4, -4, 4)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let horizontal = state.get::<LuaTable>("horizontal").unwrap();
    assert_eq!(
        horizontal.get::<i64>("tx").unwrap(),
        3,
        "sweeps tile columns in order"
    );
    assert_eq!(horizontal.get::<i64>("ty").unwrap(), 0);
    let into_solid = state.get::<LuaTable>("into_solid").unwrap();
    assert_eq!(
        into_solid.get::<i64>("tx").unwrap(),
        2,
        "solid destination is a hit"
    );
    assert_eq!(into_solid.get::<i64>("ty").unwrap(), 2);
    let leaves = state.get::<LuaTable>("leaves").unwrap();
    assert_eq!(
        leaves.get::<i64>("tx").unwrap(),
        -1,
        "the wall it exits through"
    );
    assert_eq!(leaves.get::<i64>("ty").unwrap(), 0);
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("tile.new(0, 8, 4, 4)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("must be > 0"), "got: {err}");
    let err = lua
        .load("tile.new(8, 8, 2.5, 4)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("an integer"), "got: {err}");
    let err = lua
        .load("tile.set_solid(tile.new(8, 8, 4, 4), 4, 0)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("tx 4 outside 0..3"), "got: {err}");
    let err = lua
        .load("tile.query_rect(tile.new(8, 8, 4, 4), { x = 0, y = 0, w = 4 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("numeric 'h'"), "got: {err}");
    let err = lua
        .load("tile.raycast(tile.new(8, 8, 4, 4), 0 / 0, 0, 1, 1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("a finite number"), "got: {err}");
}
