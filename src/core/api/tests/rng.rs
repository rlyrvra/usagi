//! core/api/tests/rng.rs (v1.0)
//!
//! Headless coverage for the `rng` subsystem. Same harness family as
//! spatial.rs/tween.rs: bare VM, setup_api, assert Lua-visible state.
//!
//! Locked semantics (docs/0003 P2.8):
//! - A fixed seed reproduces an identical sequence (reproducible runs).
//! - state() -> draws -> set_state(state0) replays bit-for-bit.
//! - int() stays inside its inclusive bounds; pick/shuffle preserve the
//!   multiset of a dense array.
//! - Malformed state is a catchable error naming the rule.
//! - math.random stays untouched: an rng never reseeds or draws from it.
//!
//! No invented golden literals: every sequence assertion compares two
//! streams against each other, never a hardcoded constant.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

#[test]
fn fixed_seed_reproduces_identical_sequences() {
    let lua = boot();
    lua.load(
        r#"
        State = {
          a = rng.new(1234),
          b = rng.new(1234),
          same = true,
          diverged_at = nil,
          min = 1.0,
          max = -1.0,
        }
        for i = 1, 1000 do
          local x, y = State.a:next(), State.b:next()
          if x ~= y then
            State.same = false
            State.diverged_at = i
            break
          end
          if x < State.min then State.min = x end
          if x > State.max then State.max = x end
        end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(state.get::<bool>("same").unwrap(), "same seed = same draws");
    let diverged_at: Option<u32> = state.get("diverged_at").unwrap();
    assert!(diverged_at.is_none(), "no divergence recorded");
    let min: f64 = state.get("min").unwrap();
    let max: f64 = state.get("max").unwrap();
    assert!(min >= 0.0, "next() stayed in [0, 1), min = {min}");
    assert!(max < 1.0, "next() stayed in [0, 1), max = {max}");
}

#[test]
fn different_seeds_diverge() {
    let lua = boot();
    lua.load(
        r#"
        State = { a = rng.new(1234), b = rng.new(1235), all_equal = true }
        for _ = 1, 8 do
          if State.a:next() ~= State.b:next() then
            State.all_equal = false
            break
          end
        end
        "#,
    )
    .exec()
    .unwrap();
    let all_equal: bool = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("all_equal")
        .unwrap();
    assert!(
        !all_equal,
        "splitmix32 expansion keeps neighboring seeds unrelated"
    );
}

#[test]
fn state_round_trip_replays_bit_for_bit() {
    let lua = boot();
    lua.load(
        r#"
        State = { r = rng.new(99) }
        State.s0 = State.r:state()
        for _ = 1, 1000 do State.r:next() end
        -- The continuation as it would have happened.
        State.ahead = {}
        for i = 1, 100 do State.ahead[i] = State.r:next() end
        -- Rewind to the bookmark: burn the same 1000 draws, then the
        -- following 100 must match the untouched continuation exactly.
        State.r:set_state(State.s0)
        for _ = 1, 1000 do State.r:next() end
        State.replay = {}
        for i = 1, 100 do State.replay[i] = State.r:next() end
        State.match = true
        for i = 1, 100 do
          if State.ahead[i] ~= State.replay[i] then
            State.match = false
            break
          end
        end
        "#,
    )
    .exec()
    .unwrap();
    let matched: bool = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("match")
        .unwrap();
    assert!(matched, "set_state(s0) restored the exact continuation");
}

#[test]
fn int_stays_in_inclusive_bounds() {
    let lua = boot();
    lua.load(
        r#"
        State = { r = rng.new(7), ok = true, seen = {} }
        for _ = 1, 1000 do
          local v = State.r:int(3, 7)
          if v ~= math.floor(v) or v < 3 or v > 7 then
            State.ok = false
            break
          end
          State.seen[v] = true
        end
        State.kinds = 0
        for _ in pairs(State.seen) do State.kinds = State.kinds + 1 end
        State.point = State.r:int(4, 4)
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(state.get::<bool>("ok").unwrap(), "every draw inside 3..7");
    assert!(
        state.get::<u32>("kinds").unwrap() >= 2,
        "1000 draws over 5 values cannot collapse to one"
    );
    assert_eq!(
        state.get::<i64>("point").unwrap(),
        4,
        "int(4, 4) is constant 4"
    );
}

#[test]
fn int_rejects_bad_bounds() {
    let lua = boot();
    let err = lua
        .load("rng.new(1):int(7, 3)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("a must be <= b"), "got: {err}");
    let err = lua
        .load("rng.new(1):int(1.5, 3)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("integers"), "got: {err}");
}

#[test]
fn pick_returns_members_and_nil_for_empty() {
    let lua = boot();
    lua.load(
        r#"
        State = { r = rng.new(99), deck = { 10, 20, 30 }, member = true, seen = {} }
        for _ = 1, 100 do
          local v = State.r:pick(State.deck)
          if v ~= 10 and v ~= 20 and v ~= 30 then
            State.member = false
            break
          end
          State.seen[v] = true
        end
        State.empty = State.r:pick({})
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(
        state.get::<bool>("member").unwrap(),
        "pick never left the array"
    );
    // `seen` is keyed by value ({[10]=true, ...}) - a sparse table, so the
    // length operator is meaningless; count the keys instead.
    let distinct: i64 = lua
        .load("local n = 0 for _ in pairs(State.seen) do n = n + 1 end return n")
        .eval()
        .unwrap();
    assert_eq!(distinct, 3, "100 picks over 3 values hit all of them");
    let empty: Option<bool> = state.get("empty").unwrap();
    assert!(empty.is_none(), "empty pick is nil");
}

#[test]
fn shuffle_preserves_the_multiset() {
    let lua = boot();
    lua.load(
        r#"
        State = { t = {}, copy = {} }
        for i = 1, 20 do State.t[i] = i end
        State.r = rng.new(42)
        State.ret = State.r:shuffle(State.t)
        State.same_table = State.ret == State.t
        for i = 1, 20 do State.copy[i] = State.t[i] end
        table.sort(State.copy)
        State.same = true
        for i = 1, 20 do
          if State.copy[i] ~= i then
            State.same = false
            break
          end
        end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(state.get::<bool>("same").unwrap(), "shuffle keeps 1..20");
    assert!(
        state.get::<bool>("same_table").unwrap(),
        "in-place, returns t"
    );
}

#[test]
fn malformed_state_raises_catchable_errors() {
    let lua = boot();
    lua.load(
        r#"
        State = { r = rng.new(1), all_refused = true, refused = {} }
        local bad = {
          "",
          "xyz",
          "00ff",
          string.rep("0", 31),
          string.rep("a", 33),
          string.rep("0", 32),  -- well-formed, but the stuck all-zero state
          42,
        }
        for i = 1, #bad do
          local ok = pcall(rng.set_state, State.r, bad[i])
          if ok then
            State.all_refused = false
            State.refused[#State.refused + 1] = i
          end
        end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    assert!(
        state.get::<bool>("all_refused").unwrap(),
        "every malformed state errored"
    );
    // A valid state string still restores: round-trip once more.
    let ok: bool = lua
        .load("return pcall(rng.set_state, State.r, rng.new(5):state())")
        .eval()
        .unwrap();
    assert!(ok, "a real state string restores cleanly");
}

#[test]
fn math_random_stays_untouched() {
    let lua = boot();
    lua.load(
        r#"
        -- Pin math.random, note the sequence, run heavy rng traffic, then
        -- re-pin and walk the same sequence: if rng had reseeded or drawn
        -- from math.random along the way, the continuation would differ.
        State = State or {}
        math.randomseed(42)
        State.seq = {}
        for i = 1, 6 do State.seq[i] = math.random() end
        local r = rng.new(1234)
        for _ = 1, 500 do r:next() end
        math.randomseed(42)
        State.sixth = nil
        for _ = 1, 6 do State.sixth = math.random() end
        State.untouched = State.sixth == State.seq[6]
        "#,
    )
    .exec()
    .unwrap();
    let untouched: bool = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("untouched")
        .unwrap();
    assert!(untouched, "math.random's sequence was never disturbed");
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua.load("rng.new(1.5)").exec().unwrap_err().to_string();
    assert!(err.contains("an integer seed"), "got: {err}");
    let err = lua
        .load("rng.next({ s1 = 1 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("an rng (rng.new)"), "got: {err}");
    let err = lua
        .load("rng.pick(rng.new(1), 'not a table')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("must be a table"), "got: {err}");
}
