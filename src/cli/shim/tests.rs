//! cli/shim/tests.rs (v1.0)
//!
//! P0 + P1 gates of the docs/0114 migration, run under BOTH engine flavors
//! (default = lua55, `--features luajit` = LuaJIT):
//!
//! - compat v1.0.0 surface + semantics (review-note 1's `compat.unpack`
//!   assertion lives here — it must be non-nil on both runtimes).
//!
//! (P1 adds the split-package oracle tests on top of this file.)
//!
//! What this cannot see: frame-by-frame behavior under real Love (the P1
//! pixel-parity probe on the notetris port runs `love .` locally; the
//! harness here is the headless oracle the probe is diffed against).
use crate::core::lua::new_lua;
use mlua::prelude::*;

/// compat v1.0.0 (the shared runtime layer).
const COMPAT_LUA: &str = include_str!("../../../examples/shims/lib/compat.lua");

/// Registers compat under `package.loaded["lib.compat"]` so `require` finds it.
fn install_compat(lua: &Lua) -> LuaResult<LuaTable> {
    let compat: LuaTable = lua.load(COMPAT_LUA).eval()?;
    let package: LuaTable = lua.globals().get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    loaded.set("lib.compat", compat.clone())?;
    Ok(compat)
}

// ─── P0: the compat layer ───────────────────────────────────────────────────

#[test]
fn compat_surface_is_complete() {
    let lua = new_lua();
    let compat = install_compat(&lua).unwrap();
    for key in [
        "bxor",
        "band",
        "bor",
        "bnot",
        "lshift",
        "rshift",
        "bit_ops",
        "unpack",
        "load",
        "has_goto",
        "goto_load",
        "goto_run",
        "goto_jump",
        "goto_pcall",
        "is_goto_error",
        "continue",
        "pcontinue",
    ] {
        let v: LuaValue = compat.get(key).unwrap();
        assert!(!v.is_nil(), "compat.{key} must exist");
    }
    // Review-note 1 (docs/0114): the v1 reference returned
    // `unpack = table.unpack`, which is nil under LuaJIT. The shipped fix
    // returns the resolved local — assert it stays non-nil on both flavors.
    let unpack: LuaValue = compat.get("unpack").unwrap();
    assert!(!unpack.is_nil(), "compat.unpack must not be nil");
}

#[test]
fn compat_backfills_the_documented_stdlib_gaps() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
return {
  atan2 = math.atan2 ~= nil,
  log10 = math.log10 ~= nil,
  idiv = math.idiv ~= nil,
  tunpack = table.unpack ~= nil,
  atan2_value = math.atan2(1, 0),
  idiv_value = math.idiv(7, 2),
  log10_value = math.log10(100),
}
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    for k in ["atan2", "log10", "idiv", "tunpack"] {
        let v: bool = r.get(k).unwrap();
        assert!(v, "{k} must be back-filled");
    }
    let atan2: f64 = r.get("atan2_value").unwrap();
    assert!((atan2 - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    let idiv: f64 = r.get("idiv_value").unwrap();
    assert_eq!(idiv, 3.0);
    let log10: f64 = r.get("log10_value").unwrap();
    assert_eq!(log10, 2.0);
}

#[test]
fn compat_bit_ops_source_and_values_match_the_flavor() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
return {
  source = c.bit_ops.source,
  and1 = c.band(0xF0F0F0F0, 0x0F0F0F0F),
  xor1 = c.bxor(0xFF, 0x0F),
  or1 = c.bor(0xF0, 0x0F),
  not_shift = c.rshift(c.bor(c.lshift(1, 8), 0xFF), 8),
}
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let source: String = r.get("source").unwrap();
    let expected = if cfg!(feature = "luajit") {
        "bit"
    } else {
        "native_5.3"
    };
    assert_eq!(source, expected, "bit source per flavor");
    // Value checks that hold for every source (positive, unambiguous ranges).
    let and1: i64 = r.get("and1").unwrap();
    assert_eq!(and1, 0);
    let xor1: i64 = r.get("xor1").unwrap();
    assert_eq!(xor1, 0xF0);
    let or1: i64 = r.get("or1").unwrap();
    assert_eq!(or1, 0xFF);
    let ns: i64 = r.get("not_shift").unwrap();
    assert_eq!(ns, 1, "lshift/bor/rshift round-trip");
}

#[test]
fn compat_has_goto_matches_a_direct_probe() {
    let lua = new_lua();
    let compat = install_compat(&lua).unwrap();
    let has: bool = compat.get("has_goto").unwrap();
    // The vendored LuaJIT is a 2.1 snapshot (goto support backported from
    // 5.2) and the lua55 flavor is Lua 5.5 — both probe true today. The
    // assertion stays probe-derived so a runtime swap can't rot it.
    let actual: bool = lua
        .load(
            r#"
local f = load("do goto done ::done:: end return true")
if not f then return false end
local ok, v = pcall(f)
return ok and v == true
"#,
        )
        .eval()
        .unwrap();
    assert_eq!(has, actual, "compat.has_goto must track the real probe");
}

#[test]
fn compat_pcontinue_preserves_loop_state() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
local seen, total = {}, 0
for i = 1, 10 do
  c.pcontinue(function()
    if i % 2 == 0 then c.continue() end
    seen[#seen + 1] = i
    total = total + i
  end)
end
return { n = #seen, total = total }
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let n: i64 = r.get("n").unwrap();
    assert_eq!(n, 5, "odd iterations only");
    let total: i64 = r.get("total").unwrap();
    assert_eq!(total, 25, "1+3+5+7+9");
}

#[test]
fn compat_pcontinue_reraises_real_errors() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
local ok, err = pcall(function()
  c.pcontinue(function() error("boom", 0) end)
end)
return { ok = ok, err = err }
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let ok: bool = r.get("ok").unwrap();
    assert!(!ok, "real errors propagate");
    let err: String = r.get("err").unwrap();
    assert_eq!(err, "boom");
}

#[test]
fn compat_goto_load_runs_a_top_level_retry_pattern() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
local run = c.goto_load([[
@label retry
attempt = attempt + 1
if attempt < 3 then
  @goto retry
end
done = true
]])
attempt, done = 0, false
run()
return { attempts = attempt, done = done }
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let attempts: i64 = r.get("attempts").unwrap();
    assert_eq!(attempts, 3, "retried until the condition cleared");
    let done: bool = r.get("done").unwrap();
    assert!(done);
}

#[test]
fn compat_goto_load_rejects_labels_inside_loops() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
local ok, err = pcall(c.goto_load, [[
for i = 1, 3 do
  @label inner
  if i < 3 then @goto inner end
end
]])
return { ok = ok, err = err }
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let ok: bool = r.get("ok").unwrap();
    assert!(!ok, "labels inside loop bodies must be rejected");
    let err: String = r.get("err").unwrap();
    assert!(
        err.contains("compat.goto_load") && err.contains("pcontinue"),
        "the error routes to pcontinue; got: {err}"
    );
}

#[test]
fn compat_goto_pcall_propagates_jump_signals() {
    let lua = new_lua();
    install_compat(&lua).unwrap();
    let script = r#"
local c = package.loaded["lib.compat"]
local ok, err = pcall(function()
  c.goto_pcall(function()
    c.goto_jump("somewhere")
  end)
end)
return { ok = ok, err = tostring(err) }
"#;
    let r: LuaTable = lua.load(script).eval().unwrap();
    let ok: bool = r.get("ok").unwrap();
    assert!(
        !ok,
        "a jump across goto_pcall re-raises (it unwinds to run_blocks)"
    );
    let err: String = r.get("err").unwrap();
    assert!(
        err.contains("compat.goto signal"),
        "signal, not a plain error: {err}"
    );
}

