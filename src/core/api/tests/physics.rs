//! core/api/tests/physics.rs (v1.0)
//!
//! Headless coverage for the `physics` subsystem. Same harness as
//! `timer.rs`/`tween.rs`: bare VM, scripted dt through manual
//! `physics.step` calls and the `__usagi_tick.run` seam, assert
//! Lua-visible state. No window, no raylib calls.
//!
//! Locked semantics (docs/0003 P2.5):
//! - Gravity landing: a dynamic rect settles at contact, no tunneling at
//!   1/60 over many steps.
//! - Bounce restitution exactness on one axis (bounciness 0.8 -> exactly
//!   -0.8x the incoming speed, mirrored formula, within tolerance).
//! - Layer masking: a masked pair does not collide in either direction.
//! - Static bodies never move and never accumulate reports.
//! - collisions() report shape ({ other, nx, ny }) and next-slice clearing.
//! - Fixed-step determinism: identical scripted sequences produce
//!   bit-identical positions (same ops, same order).
//! - destroy removes the world from the seam; the accumulator pass-through
//!   is exact when dt == world.fixed.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

fn tick_run(lua: &Lua) -> LuaFunction {
    lua.globals()
        .get::<LuaTable>("__usagi_tick")
        .unwrap()
        .get::<LuaFunction>("run")
        .unwrap()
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
fn seam_order_anim_then_physics() {
    let lua = boot();
    let names = order_names(&lua);
    let anim_pos = names.iter().position(|n| n == "anim").unwrap();
    let physics_pos = names.iter().position(|n| n == "physics").unwrap();
    assert!(
        anim_pos < physics_pos,
        "physics ticks after anim, got {names:?}"
    );
    assert_eq!(
        physics_pos,
        anim_pos + 1,
        "physics is the next subsystem after anim, got {names:?}"
    );
}

#[test]
fn gravity_landing_settles_without_tunneling() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 300 })
        State.floor = physics.body(State.w, "rect",
          { x = -40, y = 120, w = 400, h = 16 }, { static = true, layer = "world" })
        State.box = physics.body(State.w, "rect", { x = 100, y = 40, w = 16, h = 16 })
        State.max_y = 0
        for _ = 1, 300 do
          physics.step(State.w, 1 / 60)
          if State.box.y > State.max_y then State.max_y = State.box.y end
        end
        State.settled_y = State.box.y
        State.settled_vy = State.box.vy
        physics.step(State.w, 1 / 60)
        State.after_y = State.box.y
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    // Resting: box bottom touches the floor top (120 - 16 = 104), tangent.
    let settled_y: f64 = state.get("settled_y").unwrap();
    assert!(
        (settled_y - 104.0).abs() < 1e-6,
        "settles at contact, y = {settled_y}"
    );
    let settled_vy: f64 = state.get("settled_vy").unwrap();
    assert!(
        settled_vy.abs() < 1e-9,
        "vertical speed zeroed, vy = {settled_vy}"
    );
    let max_y: f64 = state.get("max_y").unwrap();
    assert!(
        max_y < 108.0,
        "no tunneling past the floor top by more than one step, max_y = {max_y}"
    );
    let after_y: f64 = state.get("after_y").unwrap();
    assert!(
        (after_y - 104.0).abs() < 1e-6,
        "stays settled on further steps, y = {after_y}"
    );
}

#[test]
fn bounce_restitution_is_exact_on_one_axis() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 300 })
        physics.body(State.w, "rect", { x = -40, y = 120, w = 400, h = 16 },
                     { static = true, layer = "world" })
        State.ball = physics.body(State.w, "circle", { x = 20, y = 40, r = 4 },
                                  { bounciness = 0.8 })
        State.vy_prev = State.ball.vy
        State.impact_vy = nil
        State.impact_ny = nil
        for _ = 1, 300 do
          physics.step(State.w, 1 / 60)
          local hits = physics.collisions(State.w, State.ball)
          if #hits > 0 and not State.impact_vy then
            State.impact_vy = State.ball.vy
            State.vy_incoming = State.vy_prev
            State.impact_ny = hits[1].ny
          end
          State.vy_prev = State.ball.vy
        end
        -- Mirror of the engine's response for friction = 0, floor face
        -- contact: v' = -e * (v + g * dt). Same ops, same order.
        State.expected = -0.8 * (State.vy_incoming + 300 * (1 / 60))
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let impact_vy: f64 = state.get("impact_vy").unwrap();
    let expected: f64 = state.get("expected").unwrap();
    assert!(
        (impact_vy - expected).abs() < 1e-9,
        "reflected speed = -0.8x incoming: {impact_vy} vs {expected}"
    );
    assert!(impact_vy < 0.0, "bounced upward, vy = {impact_vy}");
    assert_eq!(
        state.get::<f64>("impact_ny").unwrap(),
        -1.0,
        "floor push is up"
    );
}

#[test]
fn layer_masking_keeps_masked_pairs_apart() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 0 })
        State.wall = physics.body(State.w, "rect",
          { x = 100, y = 0, w = 10, h = 200 }, { static = true, layer = "world" })
        -- Crate BETWEEN the spawn and the wall, on its own layer with a
        -- mask that skips bullets: neither side may resolve the pair.
        State.crate = physics.body(State.w, "rect", { x = 70, y = 80, w = 16, h = 40 },
          { static = true, layer = "crate", mask = { "crate" } })
        -- Ghost bullet: mask skips the crate layer, so it flies THROUGH
        -- the crate and stops at the wall beyond it (center = 100 - r).
        State.ghost = physics.body(State.w, "circle", { x = 50, y = 100, r = 4 },
          { layer = "bullet", mask = { "world" } })
        State.ghost.vx = 60
        -- Control: default mask (nil = all) stops at the crate
        -- (center = 70 - r).
        State.solid = physics.body(State.w, "circle", { x = 40, y = 90, r = 4 },
          { layer = "bullet" })
        State.solid.vx = 60
        for _ = 1, 120 do
          physics.step(State.w, 1 / 60)
          -- The report is per-slice and cleared next step: capture the
          -- FIRST contact inside the loop, not after the run.
          if not State.solid_hit_n then
            local hits = physics.collisions(State.w, State.solid)
            if #hits > 0 then
              State.solid_hit_n = #hits
              State.solid_hit_crate = hits[1].other == State.crate
            end
          end
        end
        State.ghost_x = State.ghost.x
        State.solid_x = State.solid.x
        State.crate_x = State.crate.x
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let ghost_x: f64 = state.get("ghost_x").unwrap();
    assert!(
        (ghost_x - 96.0).abs() < 1e-6,
        "ghost passed the crate and met the wall, x = {ghost_x}"
    );
    let solid_x: f64 = state.get("solid_x").unwrap();
    assert!(
        (solid_x - 66.0).abs() < 1e-6,
        "solid stops at the crate, x = {solid_x}"
    );
    assert_eq!(state.get::<i64>("solid_hit_n").unwrap(), 1, "one contact");
    assert!(
        state.get::<bool>("solid_hit_crate").unwrap(),
        "the contact names the crate body"
    );
    let crate_x: f64 = state.get("crate_x").unwrap();
    assert_eq!(crate_x, 70.0, "static crate never moved");
}

#[test]
fn static_bodies_never_move() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 300 })
        State.floor = physics.body(State.w, "rect", { x = 0, y = 150, w = 320, h = 16 },
                                   { static = true, layer = "world" })
        State.box = physics.body(State.w, "rect", { x = 40, y = 20, w = 12, h = 12 })
        for _ = 1, 240 do
          physics.step(State.w, 1 / 60)
        end
        State.moved = State.floor.x ~= 0 or State.floor.y ~= 150
          or State.floor.vx ~= 0 or State.floor.vy ~= 0
        State.floor_hits = #physics.collisions(State.w, State.floor)
        State.box_rests = math.abs(State.box.y + 12 - 150) < 1e-6
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(
        !state.get::<bool>("moved").unwrap(),
        "static body untouched"
    );
    assert_eq!(
        state.get::<i64>("floor_hits").unwrap(),
        0,
        "static bodies never initiate, so no reports"
    );
    assert!(
        state.get::<bool>("box_rests").unwrap(),
        "the dynamic box landed"
    );
}

#[test]
fn collisions_report_shape_and_clearing() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 300 })
        State.floor = physics.body(State.w, "rect", { x = -40, y = 120, w = 400, h = 16 },
                                   { static = true, layer = "world" })
        -- Spawn overlapping the floor: the first slice must report it.
        State.box = physics.body(State.w, "rect", { x = 100, y = 119, w = 16, h = 16 })
        physics.step(State.w, 1 / 60)
        State.hits = physics.collisions(State.w, State.box)
        State.n_first = #State.hits
        State.hit_other = State.hits[1] and State.hits[1].other or nil
        State.hit_is_floor = State.hits[1] and State.hits[1].other == State.floor or false
        State.hit_nx = State.hits[1] and State.hits[1].nx or nil
        State.hit_ny = State.hits[1] and State.hits[1].ny or nil
        -- Kill gravity and motion: the box sits tangent, the next slice
        -- has no contact and the report must be empty.
        State.w.gravity.y = 0
        State.box.vy = 0
        physics.step(State.w, 1 / 60)
        State.n_second = #physics.collisions(State.w, State.box)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(
        state.get::<i64>("n_first").unwrap(),
        1,
        "one contact recorded"
    );
    assert!(
        state.get::<bool>("hit_is_floor").unwrap(),
        "report names the floor body"
    );
    assert_eq!(state.get::<f64>("hit_nx").unwrap(), 0.0);
    assert_eq!(
        state.get::<f64>("hit_ny").unwrap(),
        -1.0,
        "pushed up off the floor"
    );
    assert_eq!(
        state.get::<i64>("n_second").unwrap(),
        0,
        "report cleared at the next slice"
    );
    let err = lua
        .load("physics.collisions(State.w, { id = 999 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("not a body of this world"),
        "foreign body errors, got: {err}"
    );
}

#[test]
fn fixed_step_determinism_and_accumulator_passthrough() {
    let script = r#"
        State = {}
        State.w = physics.new({ gravity_y = 250 })
        physics.body(State.w, "rect", { x = -40, y = 140, w = 400, h = 16 },
                     { static = true, layer = "world" })
        State.ball = physics.body(State.w, "circle", { x = 30, y = 10, r = 5 },
                                  { bounciness = 0.6, friction = 0.05 })
        State.ball.vx = 37
        for i = 1, 3 do
          physics.body(State.w, "rect", { x = 60 + i * 30, y = 100, w = 14, h = 14 },
                       { friction = 0.2, layer = "crate" })
        end
        -- One seam run at exactly the fixed step: pass-through, one slice,
        -- accumulator back to zero EXACTLY (dt - fixed == 0 in floats).
        local __tick = __usagi_tick
        __tick.run(1 / 60)
        State.acc = State.w.accumulator
        -- 240 more seam runs: a lively scripted sequence (bounce, friction,
        -- crate pushes) that must replay bit-identically.
        for _ = 1, 240 do
          __tick.run(1 / 60)
        end
        local out = {}
        for i = 1, #State.w.bodies do
          local b = State.w.bodies[i]
          out[#out + 1] = b.id .. ":" .. string.format("%.17g,%.17g", b.x, b.y)
        end
        State.positions = table.concat(out, ";")
        -- Two slices' worth of dt in one call: two slices run. The
        -- expected y mirrors the engine's ops in the engine's order.
        State.w2 = physics.new({ gravity_y = 300 })
        State.ball2 = physics.body(State.w2, "circle", { x = 0, y = 0, r = 1 })
        State.w2.paused = true -- keep the seam out of the manual step below
        physics.step(State.w2, 1 / 30)
        State.two_slice_y = State.ball2.y
        local dt = 1 / 60
        State.expected_y = (300 * dt) * dt + (300 * dt + 300 * dt) * dt
    "#;
    let lua1 = boot();
    lua1.load(script).exec().unwrap();
    let lua2 = boot();
    lua2.load(script).exec().unwrap();
    let state1 = lua1.globals().get::<LuaTable>("State").unwrap();
    let state2 = lua2.globals().get::<LuaTable>("State").unwrap();
    let pos1: String = state1.get("positions").unwrap();
    let pos2: String = state2.get("positions").unwrap();
    assert_eq!(pos1, pos2, "identical scripts must replay bit-identically");
    assert!(!pos1.is_empty(), "positions recorded");
    assert_eq!(
        state1.get::<f64>("acc").unwrap(),
        0.0,
        "accumulator pass-through: dt == fixed leaves exactly 0"
    );
    let two_slice_y: f64 = state1.get("two_slice_y").unwrap();
    let expected_y: f64 = state1.get("expected_y").unwrap();
    assert!(
        (two_slice_y - expected_y).abs() < 1e-12,
        "dt = 1/30 runs two 1/60 slices of semi-implicit Euler: {two_slice_y} vs {expected_y}"
    );
}

#[test]
fn destroy_removes_world_from_tick_and_grid() {
    let lua = boot();
    lua.load(
        r#"
        State = {}
        State.w = physics.new({ gravity_y = 300 })
        State.b = physics.body(State.w, "circle", { x = 0, y = 0, r = 4 })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // dt as f64: the pass-through assertions need dt EXACTLY the fixed
    // step (an f32 1/60 would leave float dust in the accumulator).
    let step = 1.0_f64 / 60.0;
    for _ in 0..30 {
        run.call::<()>(step).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let w = state.get::<LuaTable>("w").unwrap();
    let b = state.get::<LuaTable>("b").unwrap();
    let y_live: f64 = b.get("y").unwrap();
    assert!(
        y_live > 0.0,
        "the seam stepped the live world, y = {y_live}"
    );
    let acc: f64 = w.get("accumulator").unwrap();
    assert_eq!(acc, 0.0, "pass-through keeps the accumulator clean");
    lua.load("physics.destroy(State.w)").exec().unwrap();
    let grid_count: u32 = lua
        .load("return spatial.count(State.w.broad)")
        .eval()
        .unwrap();
    assert_eq!(grid_count, 0, "destroy emptied the spatial grid");
    let y_before: f64 = b.get("y").unwrap();
    for _ in 0..30 {
        run.call::<()>(step).unwrap();
    }
    let y_after: f64 = b.get("y").unwrap();
    assert_eq!(y_before, y_after, "destroyed world is no longer ticked");
    let acc: f64 = w.get("accumulator").unwrap();
    assert_eq!(acc, 0.0, "and the accumulator stopped accumulating");
}
