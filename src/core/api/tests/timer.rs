//! core/api/tests/timer.rs (v1.0)
//!
//! Headless coverage for the `timer` subsystem and the `__usagi_tick`
//! seam contract it rides. No window: build a bare VM via `setup_api`,
//! drive `__usagi_tick.run(dt)` with scripted dt sequences, and assert
//! Lua-visible state — the same measurement the engine's frame loop
//! feeds the seam (the frame-loop call site itself is a one-line
//! `run_subsystem_ticks` whose gating is covered by construction: pause
//! and hitstop skip the whole branch).
//!
//! Locked semantics (docs/0003 P1.1):
//! - `after` fires once, at the right frame, with no double-fire.
//! - `every(count=3)` fires exactly 3 times and removes itself.
//! - cancel-during-callback and clear-from-callback are legal.
//! - pause_all/resume_all gate firing without dropping entries.
//! - Seam order: the timer's ticker is registered once, first in the
//!   order list; reload keeps state (module identity) and never
//!   duplicates the registration.

use crate::core::api::setup_api;
use mlua::prelude::*;

/// Builds a bare VM with the API (and therefore the seam + timer) installed.
fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

/// The seam function, fetched the same way the session caches it.
fn tick_run(lua: &Lua) -> LuaFunction {
    lua.globals()
        .get::<LuaTable>("__usagi_tick")
        .unwrap()
        .get::<LuaFunction>("run")
        .unwrap()
}

/// Collects the seam's registration names in tick order.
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
fn seam_is_installed_with_timer_registered_once() {
    let lua = boot();
    let names = order_names(&lua);
    // Timer registered exactly once, first in tick order (the seam grows
    // as subsystems land: tween, anim follow — never before timer).
    assert_eq!(
        names.iter().filter(|n| n.as_str() == "timer").count(),
        1,
        "exactly one timer registration, got {names:?}"
    );
    assert_eq!(names[0], "timer", "timer ticks first, got {names:?}");
    // Re-running setup_api on the same VM (headless callers may) must not
    // duplicate: the seam itself is replaced wholesale, and the fresh timer
    // registers into the fresh seam exactly once.
    setup_api(&lua, false).unwrap();
    let names = order_names(&lua);
    assert_eq!(
        names.iter().filter(|n| n.as_str() == "timer").count(),
        1,
        "no duplicate registration, got {names:?}"
    );
}

#[test]
fn after_fires_once_at_the_right_frame() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0, last_frame = nil }
        Frame = 0
        timer.after(0.5, function()
          State.fired = State.fired + 1
          State.last_frame = Frame
        end)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    // Frame 29 (0.4833s accumulated): not yet.
    for _ in 0..29 {
        lua.globals().set("Frame", 29).unwrap();
        run.call::<()>(step).unwrap();
    }
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        0
    );
    // Frame 30 crosses 0.5s.
    lua.globals().set("Frame", 30).unwrap();
    run.call::<()>(step).unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("fired").unwrap(), 1);
    assert_eq!(state.get::<u32>("last_frame").unwrap(), 30);
    // And never again.
    for _ in 0..30 {
        run.call::<()>(step).unwrap();
    }
    assert_eq!(state.get::<u32>("fired").unwrap(), 1);
}

#[test]
fn every_count_fires_exactly_n_times() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0 }
        timer.every(0.25, function() State.fired = State.fired + 1 end, { count = 3 })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    // 90 frames = 1.5s = 3 fires at 0.25/0.5/0.75/1.0/1.25/1.5 -> exactly 3.
    for _ in 0..90 {
        run.call::<()>(step).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("fired").unwrap(), 3);
    // Removed itself: nothing pending.
    let count: u32 = lua.load("return timer.count()").eval().unwrap();
    assert_eq!(count, 0);
}

#[test]
fn after_frames_counts_ticks_not_seconds() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0 }
        timer.after_frames(10, function() State.fired = State.fired + 1 end)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // dt irrelevant: ticks are what count.
    for _ in 0..9 {
        run.call::<()>(1.0).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("fired").unwrap(), 0);
    run.call::<()>(1.0).unwrap();
    assert_eq!(state.get::<u32>("fired").unwrap(), 1);
}

#[test]
fn cancel_inside_callback_is_legal() {
    let lua = boot();
    lua.load(
        r#"
        State = { a = 0, b = 0 }
        -- The canceller is registered FIRST, so in the sweep where both are
        -- due it fires (and cancels) before the `after` gets its turn.
        -- (Also: the closure must close over the local, so the local is
        -- declared before the callback, assigned after.)
        local other
        timer.every(0.1, function()
          State.a = State.a + 1
          timer.cancel(other)   -- cancel a DIFFERENT timer mid-callback
        end, { count = 1 })
        other = timer.after(0.1, function() State.b = State.b + 1 end)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    for _ in 0..12 {
        run.call::<()>(step).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("a").unwrap(), 1, "every fired once at 0.1");
    assert_eq!(state.get::<u32>("b").unwrap(), 0, "cancelled before firing");
}

#[test]
fn clear_from_callback_skips_the_rest_of_the_sweep() {
    let lua = boot();
    lua.load(
        r#"
        State = { a = 0, b = 0 }
        timer.after(0.1, function()
          State.a = State.a + 1
          timer.clear()
        end)
        timer.after(0.1, function() State.b = State.b + 1 end)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    for _ in 0..12 {
        run.call::<()>(step).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("a").unwrap(), 1);
    assert_eq!(state.get::<u32>("b").unwrap(), 0, "cleared mid-sweep");
}

#[test]
fn pause_all_gates_without_dropping() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0 }
        timer.every(0.2, function() State.fired = State.fired + 1 end, { count = 1 })
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    // Pause for 1 second: nothing fires, entry stays live.
    lua.load("timer.pause_all()").exec().unwrap();
    for _ in 0..60 {
        run.call::<()>(step).unwrap();
    }
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        0
    );
    let count: u32 = lua.load("return timer.count()").eval().unwrap();
    assert_eq!(count, 1, "paused entries stay live");
    // Resume: the interval picks up where it left off (0.2s in).
    lua.load("timer.resume_all()").exec().unwrap();
    for _ in 0..60 {
        run.call::<()>(step).unwrap();
    }
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        1
    );
}

#[test]
fn zero_second_timer_from_callback_defers_one_frame() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0, frame = nil }
        Frame = 0
        timer.after(0.1, function()
          State.frame = Frame
          timer.after(0, function()
            State.fired = State.fired + 1
            State.second_frame = Frame
          end)
        end)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f32 / 60.0;
    // Six ticks cross 0.1s (the scripted frame numbers only name the tick
    // for the assertions below).
    for i in 1..=5 {
        lua.globals().set("Frame", i).unwrap();
        run.call::<()>(step).unwrap();
    }
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<Option<u32>>("frame").unwrap(), None, "not yet");
    lua.globals().set("Frame", 6).unwrap();
    run.call::<()>(step).unwrap();
    assert_eq!(
        state.get::<u32>("fired").unwrap(),
        0,
        "outer fired, chained defers"
    );
    assert_eq!(
        state.get::<u32>("frame").unwrap(),
        6,
        "outer fired on tick 6"
    );
    lua.globals().set("Frame", 7).unwrap();
    run.call::<()>(step).unwrap();
    assert_eq!(
        state.get::<u32>("fired").unwrap(),
        1,
        "chained fires next tick"
    );
    assert_eq!(state.get::<u32>("second_frame").unwrap(), 7);
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("timer.after(\"x\", function() end)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("timer.after: arg 1 must be a number, got string"),
        "got: {err}"
    );
    let err = lua
        .load("timer.every(0, function() end)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("timer.every: arg 1 must be a number > 0"),
        "got: {err}"
    );
    let err = lua
        .load("timer.every(1, function() end, { count = 0 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("opts.count must be >= 1"), "got: {err}");
}

#[test]
fn immediate_fires_now_and_does_not_count_against_count() {
    let lua = boot();
    lua.load(
        r#"
        State = { fired = 0 }
        timer.every(10, function() State.fired = State.fired + 1 end,
                    { count = 2, immediate = true })
        "#,
    )
    .exec()
    .unwrap();
    // immediate fired exactly once at registration.
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        1
    );
    let run = tick_run(&lua);
    // 20s of ticks: the scheduled fires at 10s and 20s, then it removes
    // itself (count = 2 refers to scheduled fires, not the immediate one).
    for _ in 0..(20 * 60) {
        run.call::<()>(1.0 / 60.0).unwrap();
    }
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        3
    );
}

#[test]
fn reload_keeps_state_and_does_not_duplicate_registration() {
    // The reload contract: pending timers survive a save (module identity),
    // and the seam still holds exactly one timer entry. Drives the same
    // seam a live reload leaves in place: reloads only re-run game chunks,
    // never runtime files, so no re-registration can happen.
    let lua = boot();
    lua.load(
        r#"
        State = State or { armed = false, fired = 0 }
        if not State.armed then
          State.armed = true
          timer.after(1.0, function() State.fired = State.fired + 1 end)
        end
        "#,
    )
    .exec()
    .unwrap();
    // "Reload": re-run the game chunk (what a save does). The seam and the
    // timer module are untouched.
    lua.load(
        r#"
        State = State or { armed = false, fired = 0 }
        if not State.armed then
          State.armed = true
          timer.after(1.0, function() State.fired = State.fired + 1 end)
        end
        "#,
    )
    .exec()
    .unwrap();
    let count: u32 = lua.load("return timer.count()").eval().unwrap();
    assert_eq!(count, 1, "the reload guard kept one pending timer");
    let names = order_names(&lua);
    assert_eq!(
        names.iter().filter(|n| n.as_str() == "timer").count(),
        1,
        "still exactly one timer registration, got {names:?}"
    );
    let run = tick_run(&lua);
    for _ in 0..60 {
        run.call::<()>(1.0 / 60.0).unwrap();
    }
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("fired")
            .unwrap(),
        1,
        "the pre-reload timer still fired across the save"
    );
}
