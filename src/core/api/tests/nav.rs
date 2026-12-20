//! core/api/tests/nav.rs (v1.0)
//!
//! Headless coverage for the `nav` pathfinding subsystem. Same harness
//! family: bare VM, assert Lua-visible state. No window, no raylib calls.
//!
//! Locked semantics (docs/0003 P2.7):
//! - A* over a binary heap is OPTIMAL on known grids (octile heuristic,
//!   per-tile entry costs); assertions use only hand-provable lengths.
//! - 8-dir default with the corner-cut guard: a diagonal move needs BOTH
//!   orthogonal neighbors open; `reject_diagonal_corners = false` lifts it.
//! - Unreachable (walled off, or a blocked / out-of-bounds endpoint)
//!   returns nil; a self-path short-circuits to the one-tile array.
//! - `opts.limit` expansion budget errors naming the limit.
//! - Tile cost steers the route around expensive tiles.
//! - nav is pull-based: no tick registration; grids survive a re-run
//!   chunk (plain data) and the A* scratch resets per call.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

fn order_names(lua: &Lua) -> Vec<String> {
    let order: LuaTable = lua
        .globals()
        .get::<LuaTable>("__usagi_tick")
        .unwrap()
        .get("order")
        .unwrap();
    let mut names = Vec::new();
    for i in 1..=order.raw_len() {
        names.push(
            order
                .get::<LuaTable>(i)
                .unwrap()
                .get::<String>("name")
                .unwrap(),
        );
    }
    names
}

#[test]
fn nav_is_pull_based_no_tick_registration() {
    let lua = boot();
    let names = order_names(&lua);
    assert!(
        !names.iter().any(|n| n == "nav"),
        "nav must not self-register, got {names:?}"
    );
}

#[test]
fn optimal_path_on_known_grids() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        -- Empty 5x5: (1,1) -> (5,5) is dx == dy == 4, so the octile optimum
        -- is 4 diagonal steps -> 5 tiles. Provable, not invented.
        State.g = nav.grid(5, 5)
        State.open_path = nav.path(State.g, { x = 1, y = 1 }, { x = 5, y = 5 })
        -- Wall the x=3 column except the top and bottom rows. Every route
        -- must LAND on (3,1) or (3,5) (moves shift x by at most 1). Case
        -- (3,1): 2 steps in; out needs dy=4, so a 4-step exit would have
        -- to open with a diagonal -- (3,1)->(4,2) hugs the blocked (3,2),
        -- which the guard rejects, and (3,1)->(3,2) is the wall itself --
        -- so the exit costs >= 5. Case (3,5): the last step in must come
        -- from (2,5) (a diagonal from (2,4) hugs (3,4); (3,4) is wall),
        -- so >= 5 steps in, +2 out. Both cases: exactly 7 steps -> 8
        -- tiles, and 6 is impossible. Provable, not invented.
        for ty = 2, 4 do
          nav.set_cost(State.g, 3, ty, math.huge)
        end
        State.detour = nav.path(State.g, { x = 1, y = 1 }, { x = 5, y = 5 })
        -- 4-dir on the empty 5x5: manhattan 8 steps -> 9 tiles. Provable.
        State.four_dir = nav.path(State.g, { x = 1, y = 1 }, { x = 5, y = 5 },
                                  { diagonal = false })
        State.endpoints_ok = State.open_path[1].x == 1
          and State.open_path[1].y == 1
          and State.open_path[#State.open_path].x == 5
          and State.open_path[#State.open_path].y == 5
        -- The detour must actually cross the wall gap (some x=3 tile).
        State.crosses_gap = false
        for _, t in ipairs(State.detour) do
          if t.x == 3 then State.crosses_gap = true end
        end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let open_len = state.get::<LuaTable>("open_path").unwrap().raw_len();
    assert_eq!(open_len, 5, "4 diagonal steps -> 5 tiles");
    let detour_len = state.get::<LuaTable>("detour").unwrap().raw_len();
    assert_eq!(detour_len, 8, "guard-aware provable detour: 7 steps");
    assert!(detour_len > open_len, "detour is longer than the open path");
    let four_len = state.get::<LuaTable>("four_dir").unwrap().raw_len();
    assert_eq!(four_len, 9, "4-dir manhattan is 8 steps -> 9 tiles");
    assert!(state.get::<bool>("endpoints_ok").unwrap());
    assert!(state.get::<bool>("crosses_gap").unwrap());
}

#[test]
fn corner_cut_guard_blocks_diagonals() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.g = nav.grid(3, 3)
        nav.set_cost(State.g, 2, 1, math.huge)
        -- Diagonal (1,1) -> (2,2) cuts the blocked (2,1) corner: with the
        -- guard it is rejected and the route goes (1,1) -> (1,2) -> (2,2).
        State.guarded = nav.path(State.g, { x = 1, y = 1 }, { x = 2, y = 2 })
        State.via = { x = State.guarded[2].x, y = State.guarded[2].y }
        -- Lifting the guard allows the single diagonal step.
        State.uncut = nav.path(State.g, { x = 1, y = 1 }, { x = 2, y = 2 },
                               { reject_diagonal_corners = false })
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let guarded = state.get::<LuaTable>("guarded").unwrap();
    assert_eq!(guarded.raw_len(), 3, "guard forces the two-step route");
    let via = state.get::<LuaTable>("via").unwrap();
    assert_eq!(via.get::<i64>("x").unwrap(), 1);
    assert_eq!(via.get::<i64>("y").unwrap(), 2, "routes via the open side");
    let uncut = state.get::<LuaTable>("uncut").unwrap();
    assert_eq!(uncut.raw_len(), 2, "no guard: one diagonal step");
}

#[test]
fn unreachable_and_blocked_endpoints_return_nil() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.g = nav.grid(5, 5)
        for ty = 1, 5 do
          nav.set_cost(State.g, 3, ty, math.huge) -- full wall: split map
        end
        State.walled = nav.path(State.g, { x = 1, y = 1 }, { x = 5, y = 5 })
        State.out_of_bounds = nav.path(State.g, { x = 1, y = 1 }, { x = 9, y = 9 })
        -- A single blocked tile as an endpoint.
        nav.set_cost(State.g, 2, 2, math.huge)
        State.blocked_goal = nav.path(State.g, { x = 1, y = 1 }, { x = 2, y = 2 })
        State.blocked_start = nav.path(State.g, { x = 2, y = 2 }, { x = 4, y = 4 })
        State.self_path = nav.path(State.g, { x = 2, y = 2 }, { x = 2, y = 2 })
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    for key in ["walled", "blocked_goal", "blocked_start", "out_of_bounds"] {
        let v: Option<LuaTable> = state.get(key).unwrap();
        assert!(v.is_none(), "{key} must be nil");
    }
    // A self-path is the one-tile array even on a blocked tile: nothing
    // to traverse, so walkability cannot matter.
    let self_path = state.get::<LuaTable>("self_path").unwrap();
    assert_eq!(self_path.raw_len(), 1);
}

#[test]
fn expansion_budget_errors_naming_the_limit() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        -- A blocked or out-of-bounds endpoint short-circuits to nil before
        -- any expansion, so the budget needs a goal that LOOKS valid but
        -- is sealed off: a vault wall in a big open grid forces a full
        -- flood -- exactly the "bad call" the budget exists for.
        State.g = nav.grid(24, 24)
        for tx = 2, 4 do
          nav.set_cost(State.g, tx, 2, math.huge)
          nav.set_cost(State.g, tx, 4, math.huge)
        end
        nav.set_cost(State.g, 2, 3, math.huge)
        nav.set_cost(State.g, 4, 3, math.huge)
        State.ok, State.err = pcall(nav.path, State.g,
                                    { x = 12, y = 12 }, { x = 3, y = 3 },
                                    { limit = 10 })
        -- The default budget is roomy enough for a real route.
        State.routed = nav.path(State.g, { x = 12, y = 12 }, { x = 24, y = 24 })
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(!state.get::<bool>("ok").unwrap(), "over-budget call errors");
    let err: String = state.get("err").unwrap();
    assert!(err.contains("limit"), "error names the limit: {err}");
    assert!(err.contains("10"), "error names the limit value: {err}");
    assert!(err.contains("nav.path"), "error is module-prefixed: {err}");
    let routed = state.get::<LuaTable>("routed").unwrap();
    assert_eq!(routed.raw_len(), 13, "default budget completes the route");
}

#[test]
fn cost_steers_the_route_around_mud() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.g = nav.grid(3, 3)
        nav.set_cost(State.g, 2, 2, 100) -- mud in the straight line's way
        State.p = nav.path(State.g, { x = 1, y = 2 }, { x = 3, y = 2 })
        State.mid = { x = State.p[2].x, y = State.p[2].y }
        State.mud_cost = nav.cost(State.g, 2, 2)
        State.oob_cost = nav.cost(State.g, 0, 1)
        -- Control: the same query on an all-1 grid walks straight through.
        State.g2 = nav.grid(3, 3)
        State.p2 = nav.path(State.g2, { x = 1, y = 2 }, { x = 3, y = 2 })
        State.mid2 = { x = State.p2[2].x, y = State.p2[2].y }
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let p = state.get::<LuaTable>("p").unwrap();
    assert_eq!(p.raw_len(), 3, "the cheap detour is still 2 steps");
    let mid = state.get::<LuaTable>("mid").unwrap();
    assert_eq!(mid.get::<i64>("x").unwrap(), 2, "detour still passes x=2");
    assert_ne!(
        mid.get::<i64>("y").unwrap(),
        2,
        "the route avoids the 100-cost middle tile"
    );
    assert_eq!(state.get::<f64>("mud_cost").unwrap(), 100.0);
    assert_eq!(state.get::<f64>("oob_cost").unwrap(), f64::INFINITY);
    let mid2 = state.get::<LuaTable>("mid2").unwrap();
    assert_eq!(mid2.get::<i64>("x").unwrap(), 2);
    assert_eq!(mid2.get::<i64>("y").unwrap(), 2, "control walks the middle");
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("nav.path(nav.grid(4, 4), 5, { x = 1, y = 1 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("nav.path: arg 2 must be a point table {x, y}, got number"),
        "got: {err}"
    );
    let err = lua
        .load("nav.set_cost(nav.grid(4, 4), 1, 1, 0)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("nav.set_cost: arg 4 must be a finite number > 0 or math.huge"),
        "got: {err}"
    );
    let err = lua.load("nav.grid(0, 5)").exec().unwrap_err().to_string();
    assert!(
        err.contains("nav.grid: cols and rows must be >= 1"),
        "got: {err}"
    );
    let err = lua
        .load("nav.path(nav.grid(4, 4), { x = 1, y = 1 }, { x = 2, y = 2 }, { limit = 0 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("opts.limit must be >= 1"), "got: {err}");
    let err = lua
        .load("nav.set_cost(nav.grid(4, 4), 9, 9, 1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("outside the 4 x 4 grid"), "got: {err}");
}

#[test]
fn scratch_resets_per_call_and_grids_survive_reload() {
    let lua = boot();
    lua.load(
        r#"
        State = State or {}
        if not State.g then
          State.g = nav.grid(4, 4)
          nav.set_cost(State.g, 2, 2, math.huge)
        end
        -- (1,1) -> (3,3) with (2,2) walled: 4 steps, not 3 -- the corner
        -- guard rejects the diagonals that hug the walled tile, so the
        -- route must use (2,1)/(3,1) or (1,2)/(1,3). Provable with the
        -- guard. Re-run it 50 times: the A* scratch must reset per call,
        -- so every answer is identical.
        State.length = nil
        State.stable = true
        for _ = 1, 50 do
          local p = nav.path(State.g, { x = 1, y = 1 }, { x = 3, y = 3 })
          if #p ~= 5 then State.stable = false end
          State.length = #p
        end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<i64>("length").unwrap(), 5, "guard-aware detour");
    assert!(
        state.get::<bool>("stable").unwrap(),
        "scratch reset per call"
    );
    // "Reload": re-run the game chunk. The grid survives in State (plain
    // data); the guard does not rebuild it — and the wall survives too.
    lua.load(
        r#"
        State = State or {}
        if not State.g then
          State.g = nav.grid(4, 4)
          nav.set_cost(State.g, 2, 2, math.huge)
        end
        State.reloaded_cost = nav.cost(State.g, 2, 2)
        State.reloaded = #nav.path(State.g, { x = 1, y = 1 }, { x = 3, y = 3 })
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        state.get::<f64>("reloaded_cost").unwrap(),
        f64::INFINITY,
        "the pre-reload wall is still set"
    );
    assert_eq!(state.get::<i64>("reloaded").unwrap(), 5);
}
