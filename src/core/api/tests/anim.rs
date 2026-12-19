//! core/api/tests/anim.rs (v1.0)
//!
//! Headless coverage for the `anim` subsystem. Same harness as
//! `timer.rs`/`tween.rs`: bare VM, scripted dt through `__usagi_tick.run`,
//! assert Lua-visible state.
//!
//! Locked semantics (docs/0003 P1.3):
//! - fps→frame mapping across a fixed frame count (auto-ticked through the
//!   seam with scaled dt, and manually via `anim.update`).
//! - Loop vs one-shot: looping clips cycle; one-shots hold the last frame,
//!   flip `done`, and fire `on_complete` exactly once.
//! - `on_complete` keys resolve against the owner table at fire time; a
//!   missing key errors naming it.
//! - Seam order: timer -> tween -> anim; `anim.auto` machines advance via
//!   the seam, manual machines only via `anim.update`.
//! - Reload survival: machines are game data; position survives a save.
//! - Machines are plain data: `usagi.dump` prints them.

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
fn seam_order_timer_tween_anim() {
    let lua = boot();
    let names = order_names(&lua);
    let timer_pos = names.iter().position(|n| n == "timer").unwrap();
    let tween_pos = names.iter().position(|n| n == "tween").unwrap();
    let anim_pos = names.iter().position(|n| n == "anim").unwrap();
    assert!(
        timer_pos < tween_pos && tween_pos < anim_pos,
        "seam order must be timer -> tween -> anim, got {names:?}"
    );
}

#[test]
fn fps_to_frame_mapping_auto_ticked() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = anim.new_machine({
          walk = { frames = { 1, 2, 3, 4 }, fps = 6, loop = true },
        }) }
        anim.play(State.m, "walk")
        anim.auto(State.m)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    let step = 1.0_f64 / 60.0;
    let frame_at = |lua: &Lua| -> u32 {
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<LuaTable>("m")
            .unwrap()
            .get::<u32>("frame_idx")
            .unwrap()
    };
    // At 6 fps each frame lasts 10 ticks. Tick 9: still frame 1.
    for _ in 0..9 {
        run.call::<()>(step).unwrap();
    }
    assert_eq!(frame_at(&lua), 1);
    run.call::<()>(step).unwrap();
    assert_eq!(frame_at(&lua), 2, "tick 10 advances to frame 2");
    // 40 more ticks (4 frame lengths): wraps back through 3, 4, 1, 2.
    for _ in 0..40 {
        run.call::<()>(step).unwrap();
    }
    assert_eq!(frame_at(&lua), 2, "looping clip cycles");
}

#[test]
fn manual_update_advances_scaled_dt() {
    let lua = boot();
    lua.load(
        r#"
        State = { advanced = {} }
        State.m = anim.new_machine({
          hit = { frames = { 21, 22, 23, 24 }, fps = 14, loop = false,
                  on_complete = "boom" },
        })
        anim.play(State.m, "hit")
        local run = tick
        function State.advance(n, dt)
          for _ = 1, n do anim.update(State.m, dt) end
        end
        State.completed = 0
        "#,
    )
    .exec()
    .unwrap();
    lua.load(
        r#"
        -- owner must be attached for on_complete; set via play's owner arg
        anim.play(State.m, "hit", { boom = function() State.completed = State.completed + 1 end })
        State.advance(4, 1 / 14)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert_eq!(state.get::<u32>("completed").unwrap(), 1);
    let m = state.get::<LuaTable>("m").unwrap();
    assert!(m.get::<bool>("done").unwrap(), "one-shot flipped done");
    // Extra updates after done are no-ops: on_complete does not re-fire.
    lua.load("State.advance(10, 1 / 14)").exec().unwrap();
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<u32>("completed")
            .unwrap(),
        1,
        "on_complete fires exactly once"
    );
}

#[test]
fn one_shot_holds_last_frame_then_done() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = anim.new_machine({
          boom = { frames = { 21, 22, 23 }, fps = 3, loop = false },
        }) }
        anim.play(State.m, "boom")
        anim.auto(State.m)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // fps 3: one frame per 1/3 s. 3 ticks of 1/3: all three frames shown.
    for _ in 0..3 {
        run.call::<()>(1.0 / 3.0).unwrap();
    }
    let m = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("m")
        .unwrap();
    assert!(m.get::<bool>("done").unwrap(), "one-shot is done");
    assert_eq!(
        m.get::<u32>("frame_idx").unwrap(),
        3,
        "holds the last frame"
    );
    let frame: f64 = lua.load("return anim.frame(State.m)").eval().unwrap();
    assert_eq!(frame, 23.0, "anim.frame returns the held index");
    // More ticks: still done, still the last index.
    run.call::<()>(1.0 / 3.0).unwrap();
    assert_eq!(
        lua.load("return anim.frame(State.m)")
            .eval::<f64>()
            .unwrap(),
        23.0
    );
}

#[test]
fn on_complete_missing_key_errors_naming_it() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = anim.new_machine({
          boom = { frames = { 1 }, fps = 10, loop = false,
                   on_complete = "despawn" },
        }) }
        anim.play(State.m, "boom", { other = function() end })
        "#,
    )
    .exec()
    .unwrap();
    let err = lua
        .load("anim.update(State.m, 1.0)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("on_complete key 'despawn' not found"),
        "got: {err}"
    );
}

#[test]
fn play_restarts_and_unknown_clip_names_the_clips() {
    let lua = boot();
    lua.load(
        r#"
        State = { m = anim.new_machine({
          a = { frames = { 1, 2 }, fps = 10, loop = false },
          b = { frames = { 3, 4 }, fps = 10, loop = false },
        }) }
        anim.play(State.m, "a")
        anim.auto(State.m)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // One frame length in (fps 10 -> 0.1 s per frame), then switching to
    // b restarts at frame 1.
    run.call::<()>(0.1).unwrap();
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 2);
    lua.load("anim.play(State.m, 'b')").exec().unwrap();
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 1, "play restarts at frame 1");
    let done: bool = lua.load("return anim.done(State.m)").eval().unwrap();
    assert!(!done, "play clears done");
    let err = lua
        .load("anim.play(State.m, 'nope')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("unknown clip 'nope'") && err.contains("a, b"),
        "got: {err}"
    );
}

#[test]
fn auto_registry_is_weak_and_idempotent() {
    let lua = boot();
    // Registering twice must not double-advance: auto is a set.
    lua.load(
        r#"
        State = { m = anim.new_machine({
          walk = { frames = { 1, 2 }, fps = 60, loop = false },
        }) }
        anim.play(State.m, "walk")
        anim.auto(State.m)
        anim.auto(State.m)
        anim.auto(State.m)
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // fps 60 with dt 1/60: exactly one frame advance per tick regardless
    // of how many times auto() ran.
    run.call::<()>(1.0 / 60.0).unwrap();
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 2, "one advance per tick, not three");
    // anim.halt stops seam ticking; manual update still works.
    lua.load("anim.halt(State.m)").exec().unwrap();
    run.call::<()>(1.0 / 60.0).unwrap();
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 2, "halted machine is not advanced by the seam");
    lua.load("anim.update(State.m, 1 / 60)").exec().unwrap();
    let done: bool = lua.load("return anim.done(State.m)").eval().unwrap();
    assert!(done, "manual update still advances");
}

#[test]
fn machines_are_plain_data_and_dumpable() {
    let lua = boot();
    let dump: String = lua
        .load(
            r#"
            local m = anim.new_machine({
              walk = { frames = { 1, 2, 3 }, fps = 6, loop = true },
              boom = { frames = { 21 }, fps = 4, loop = false,
                       on_complete = "boom_done" },
            })
            anim.play(m, "walk")
            return usagi.dump(m)
            "#,
        )
        .eval()
        .unwrap();
    assert!(dump.contains("walk"), "dump mentions the clip: {dump}");
    assert!(
        dump.contains("boom_done"),
        "dump shows the owner key: {dump}"
    );
    assert!(
        !dump.contains("function"),
        "machines carry no closures: {dump}"
    );
}

#[test]
fn reload_survives_playback_position() {
    let lua = boot();
    lua.load(
        r#"
        State = State or {}
        if not State.m then
          State.m = anim.new_machine({
            walk = { frames = { 1, 2, 3, 4 }, fps = 6, loop = false },
          })
          anim.play(State.m, "walk")
          anim.auto(State.m)
        end
        "#,
    )
    .exec()
    .unwrap();
    let run = tick_run(&lua);
    // 25 ticks: 2.5 frame lengths -> frame 3 is showing.
    for _ in 0..25 {
        run.call::<()>(1.0 / 60.0).unwrap();
    }
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 3, "25 ticks = 2.5 frame lengths -> frame 3");
    // "Reload": re-run the game chunk. The machine survives (it lives in
    // State); the guard does not rebuild it; auto registration persists
    // via module identity.
    lua.load(
        r#"
        State = State or {}
        if not State.m then
          State.m = anim.new_machine({
            walk = { frames = { 1, 2, 3, 4 }, fps = 6, loop = false },
          })
          anim.play(State.m, "walk")
          anim.auto(State.m)
        end
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        lua.load("return State.m.frame_idx").eval::<u32>().unwrap(),
        3
    );
    // 5 more ticks reach the next frame boundary (30 total), then the
    // clip ends one frame later.
    for _ in 0..5 {
        run.call::<()>(1.0 / 60.0).unwrap();
    }
    let idx: u32 = lua.load("return State.m.frame_idx").eval().unwrap();
    assert_eq!(idx, 4, "seam still advances the pre-reload machine");
    for _ in 0..10 {
        run.call::<()>(1.0 / 60.0).unwrap();
    }
    let done: bool = lua.load("return anim.done(State.m)").eval().unwrap();
    assert!(done, "one-shot completes after the save");
}
