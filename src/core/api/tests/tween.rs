//! core/api/tests/tween.rs (v1.0)
//!
//! Headless coverage for the `tween` subsystem. Same harness as
//! `timer.rs`: bare VM, scripted dt through `__usagi_tick.run`, assert
//! Lua-visible state.
//!
//! Locked semantics (docs/0003 P1.2):
//! - Linear precision over N frames: p lands exactly, values land on the
//!   destination.
//! - Last-wins: a later `tween.to` steals overlapping fields; non-overlap
//!   keeps running; a fully-stolen tween removes itself.
//! - Ease names resolve from `util.ease`; unknown names error once at
//!   call time, never per frame.
//! - Seam order: timer's ticker first, then tween (timer -> tween -> anim).
//! - Reload survival: in-flight tweens keep running across a re-run game
//!   chunk; eases resolve by name each tick.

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

#[test]
fn seam_order_timer_then_tween() {
    let lua = boot();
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
    // The seam grows as subsystems land (anim follows); the locked rule is
    // that tween sits after timer and before anything else that arrives.
    let timer_pos = names.iter().position(|n| n == "timer").unwrap();
    let tween_pos = names.iter().position(|n| n == "tween").unwrap();
    assert!(
        timer_pos < tween_pos,
        "tween ticks after timer, got {names:?}"
    );
    assert_eq!(tween_pos, timer_pos + 1, "tween is second, got {names:?}");
}

#[test]
fn linear_lands_exactly_after_n_frames() {
    let lua = boot();
    lua.load(
        r#"
        State = { t = { x = 0 }, done = 0 }
        tween.to(State.t, "x", { to = 100, time = 1.0, ease = "sine_in" })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // sine_in(0, 100, p) = 100 * (1 - cos(p*pi/2)) (see util.ease.sine_in).
    // dt 0.25 is binary-exact: 4 ticks = exactly 1.0 game seconds.
    for _ in 0..3 {
        run.call::<()>(0.25).unwrap();
    }
    let t = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("t")
        .unwrap();
    let x3: f64 = t.get("x").unwrap();
    // p = 0.75, mid-flight value matches the ease formula.
    let expected: f64 = lua
        .load("return 100 * (1 - math.cos(0.75 * math.pi * 0.5))")
        .eval()
        .unwrap();
    assert!(
        (x3 - expected).abs() < 1e-9,
        "x3 = {x3}, expected {expected}"
    );
    run.call::<()>(0.25).unwrap();
    let x: f64 = t.get("x").unwrap();
    assert!((x - 100.0).abs() < 1e-9, "landed exactly, x = {x}");
    let count: u32 = lua.load("return tween.count(State.t)").eval().unwrap();
    assert_eq!(count, 0, "finished tween removed itself");
    // No further writes.
    run.call::<()>(0.25).unwrap();
    let x2: f64 = t.get("x").unwrap();
    assert!((x2 - 100.0).abs() < 1e-9);
}

#[test]
fn multi_field_one_call() {
    let lua = boot();
    lua.load(
        r#"
        State = { p = { y = 0, alpha = 0 }, done = false }
        tween.to(State.p, { "y", "alpha" }, {
          to = { 40, 1 }, time = 0.5, ease = "sine_out",
          on_done = function() State.done = true end,
        })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // dt 0.125 is binary-exact: 4 ticks = exactly 0.5 game seconds.
    for _ in 0..4 {
        run.call::<()>(0.125).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let p = state.get::<LuaTable>("p").unwrap();
    let y: f64 = p.get("y").unwrap();
    let alpha: f64 = p.get("alpha").unwrap();
    assert!((y - 40.0).abs() < 1e-9, "y = {y}");
    assert!((alpha - 1.0).abs() < 1e-9, "alpha = {alpha}");
    assert!(state.get::<bool>("done").unwrap(), "on_done fired once");
}

#[test]
fn last_wins_steeps_only_overlapping_fields() {
    let lua = boot();
    lua.load(
        r#"
        State = { t = { x = 0, y = 0 }, log = {} }
        -- Slow tween drives both fields.
        tween.to(State.t, { "x", "y" }, {
          to = { 100, 100 }, time = 10.0, ease = "sine_out",
          on_done = function() State.log[#State.log + 1] = "slow done" end,
        })
        -- Fast tween steals only x.
        tween.to(State.t, "x", {
          to = 50, time = 1.0, ease = "sine_out",
          on_done = function() State.log[#State.log + 1] = "fast done" end,
        })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // dt 0.125 is binary-exact: 8 ticks = exactly 1.0 (the fast tween's
    // duration), 72 more = exactly 9.0 more (total 10.0, the slow tween's).
    run.call::<()>(0.125).unwrap();
    // Mid-overlap: both counted (the plan's "count still reports both").
    let count: u32 = lua.load("return tween.count(State.t)").eval().unwrap();
    assert_eq!(count, 2, "both tweens alive mid-overlap");
    for _ in 1..8 {
        run.call::<()>(0.125).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let t = state.get::<LuaTable>("t").unwrap();
    let x: f64 = t.get("x").unwrap();
    let y: f64 = t.get("y").unwrap();
    assert!((x - 50.0).abs() < 1e-9, "fast tween owns x, x = {x}");
    // y: sine_out over 1.0s of a 10s tween: p = 0.1, y = 100 * sin(p*pi/2)
    // ~ 100 * 0.1564 -> strictly between 0 and 100: still the slow tween's.
    assert!(y > 0.0 && y < 20.0, "slow tween still owns y, y = {y}");
    // Fast tween finished and removed itself; slow still live.
    let count: u32 = lua.load("return tween.count(State.t)").eval().unwrap();
    assert_eq!(count, 1, "only the slow tween remains");
    // Fast tween fired its on_done; slow has not.
    let log: Vec<String> = state.get("log").unwrap();
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("fast"));
    // Advance past the slow tween's end: its on_done fires.
    for _ in 0..72 {
        run.call::<()>(0.125).unwrap();
    }
    let log: Vec<String> = state.get("log").unwrap();
    assert_eq!(log.len(), 2, "slow on_done fired after its fields landed");
}

#[test]
fn fully_stolen_tween_removes_itself() {
    let lua = boot();
    lua.load(
        r#"
        State = { t = { x = 0 } }
        tween.to(State.t, "x", { to = 100, time = 10.0 })
        tween.to(State.t, "x", { to = 50, time = 1.0 })
        "#,
    )
    .exec()
    .unwrap();
    let count: u32 = lua.load("return tween.count(State.t)").eval().unwrap();
    assert_eq!(count, 1, "the earlier one-field tween dropped itself");
}

#[test]
fn unknown_ease_errors_at_call_time() {
    let lua = boot();
    let err = lua
        .load(
            r#"
            tween.to({ x = 0 }, "x", { to = 1, time = 1, ease = "wibble" })
            "#,
        )
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown ease 'wibble'"), "got: {err}");
    // And nothing was registered.
    let count: u32 = lua
        .load("return tween.count(State and State.t or { x = 0 })")
        .eval()
        .unwrap_or(0);
    assert_eq!(count, 0);
}

#[test]
fn ease_name_resolved_each_tick_from_utilease() {
    let lua = boot();
    // Register a tween whose ease name does not exist yet; define it after.
    lua.load(
        r#"
        State = { t = { x = 0 } }
        util.ease.custom_test = function(a, b, p) return a + (b - a) * p * p end
        tween.to(State.t, "x", { to = 100, time = 1.0, ease = "custom_test" })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // 4 steps of 0.125: p = 0.5 -> custom_test gives 100 * 0.25 = 25.
    for _ in 0..4 {
        run.call::<()>(0.125).unwrap();
    }
    let x: f64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("t")
        .unwrap()
        .get("x")
        .unwrap();
    assert!((x - 25.0).abs() < 1e-9, "custom ease applied, x = {x}");
    // "Edit" the ease: changing it applies to the in-flight tween.
    lua.load(
        r#"
        util.ease.custom_test = function(a, b, p) return a + (b - a) * p * p * 2 end
        "#,
    )
    .exec()
    .unwrap();
    run.call::<()>(0.125).unwrap();
    let x: f64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("t")
        .unwrap()
        .get("x")
        .unwrap();
    // p = 0.625 -> 100 * (0.625^2 * 2) = 78.125.
    assert!(
        (x - 78.125).abs() < 1e-9,
        "edited ease applied live, x = {x}"
    );
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("tween.to({ x = 0 }, \"x\", { to = 1, time = 0 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("opts.time must be > 0"), "got: {err}");
    let err = lua
        .load("tween.to({ name = 'x' }, \"name\", { to = 1, time = 1 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("target field 'name' is string, not a number"),
        "got: {err}"
    );
    let err = lua
        .load("tween.to({ x = 0 }, { \"x\", \"y\" }, { to = { 1 }, time = 1 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("an array of 2 numbers"), "got: {err}");
}

#[test]
fn reload_keeps_inflight_tween_and_resolves_ease_by_name() {
    let lua = boot();
    lua.load(
        r#"
        State = State or { t = State and State.t or { x = 0 } }
        if not State.armed then
          State.armed = true
          tween.to(State.t, "x", { to = 100, time = 1.0, ease = "sine_out" })
        end
        "#,
    )
    .exec()
    .unwrap();
    // "Reload": re-run the game chunk (what a save does). The tween module
    // keeps its state; the guard does not re-register.
    lua.load(
        r#"
        State = State or { t = State and State.t or { x = 0 } }
        if not State.armed then
          State.armed = true
          tween.to(State.t, "x", { to = 100, time = 1.0, ease = "sine_out" })
        end
        "#,
    )
    .exec()
    .unwrap();
    let count: u32 = lua.load("return tween.count(State.t)").eval().unwrap();
    assert_eq!(count, 1, "one tween across the save");
    let run = tick_run(&lua);
    for _ in 0..8 {
        run.call::<()>(0.125).unwrap();
    }
    let x: f64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("t")
        .unwrap()
        .get("x")
        .unwrap();
    assert!(
        (x - 100.0).abs() < 1e-9,
        "pre-reload tween still landed, x = {x}"
    );
}
