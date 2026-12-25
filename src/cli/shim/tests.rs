//! cli/shim/tests.rs (v1.0)
//!
//! P0 + P1 gates of the docs/0114 migration, run under BOTH engine flavors
//! (default = lua55, `--features luajit` = LuaJIT):
//!
//! - compat v1.0.0 surface + semantics (review-note 1's `compat.unpack`
//!   assertion lives here — it must be non-nil on both runtimes).
//! - The split package (core + domains) loads headlessly under the registry
//!   environment and mirrors the v2.18 monolith's global surface exactly:
//!   same keys per domain table, same types, same non-function values.
//! - Byte-lineage: every non-footer line of a domain file is either copied
//!   from the monolith or is one of the three documented `local`-drop
//!   transforms.
//!
//! What this cannot see: frame-by-frame behavior under real Love (the P1
//! pixel-parity probe on the notetris port runs `love .` locally; the
//! harness here is the headless oracle the probe is diffed against).
use crate::core::lua::new_lua;
use mlua::prelude::*;

/// compat v1.0.0 (the shared runtime layer).
const COMPAT_LUA: &str = include_str!("../../../examples/shims/lib/compat.lua");
/// The love2d bootstrap (packed verbatim as `usagi_shim/init.lua`).
const INIT_LUA: &str = include_str!("../../../examples/shims/loveify/init.lua");
/// The orchestrator body (packed as `usagi_shim/core.lua`, PACKED_ORDER
/// rewritten by the packer).
const CORE_LUA: &str = include_str!("../../../examples/shims/loveify/core.lua");
/// The v2.18 monolith — the behavior oracle (docs/0114 P1).
const LEGACY_LUA: &str =
    include_str!("../../../examples/shims/loveify/legacy/usagi_shim_v2.18.lua");
/// conf.lua ships with the love2d target (old loveify and the new packer).
const CONF_LUA: &str = include_str!("../../../examples/shims/loveify/conf.lua");

/// The packed domain set, canonical order (= the monolith's section order).
const DOMAINS: &[(&str, &str)] = &[
    (
        "gfx",
        include_str!("../../../examples/shims/loveify/domains/gfx.lua"),
    ),
    (
        "input",
        include_str!("../../../examples/shims/loveify/domains/input.lua"),
    ),
    (
        "usagi",
        include_str!("../../../examples/shims/loveify/domains/usagi.lua"),
    ),
    (
        "util",
        include_str!("../../../examples/shims/loveify/domains/util.lua"),
    ),
    (
        "sfx",
        include_str!("../../../examples/shims/loveify/domains/sfx.lua"),
    ),
    (
        "music",
        include_str!("../../../examples/shims/loveify/domains/music.lua"),
    ),
    (
        "effect",
        include_str!("../../../examples/shims/loveify/domains/effect.lua"),
    ),
    (
        "timer",
        include_str!("../../../examples/shims/loveify/domains/timer.lua"),
    ),
    (
        "tween",
        include_str!("../../../examples/shims/loveify/domains/tween.lua"),
    ),
    (
        "anim",
        include_str!("../../../examples/shims/loveify/domains/anim.lua"),
    ),
    (
        "camera",
        include_str!("../../../examples/shims/loveify/domains/camera.lua"),
    ),
    (
        "audio",
        include_str!("../../../examples/shims/loveify/domains/audio.lua"),
    ),
    (
        "rng",
        include_str!("../../../examples/shims/loveify/domains/rng.lua"),
    ),
    (
        "tile",
        include_str!("../../../examples/shims/loveify/domains/tile.lua"),
    ),
    (
        "nav",
        include_str!("../../../examples/shims/loveify/domains/nav.lua"),
    ),
    (
        "physics",
        include_str!("../../../examples/shims/loveify/domains/physics.lua"),
    ),
    (
        "spatial",
        include_str!("../../../examples/shims/loveify/domains/spatial.lua"),
    ),
    (
        "draw",
        include_str!("../../../examples/shims/loveify/domains/draw.lua"),
    ),
    (
        "preload",
        include_str!("../../../examples/shims/loveify/domains/preload.lua"),
    ),
    (
        "i18n",
        include_str!("../../../examples/shims/loveify/domains/i18n.lua"),
    ),
];

/// The Lua that serves canonical package files to the core's domain loader.
fn love_stub(lua: &Lua) -> LuaResult<()> {
    let read = lua.create_function(|_, path: String| -> LuaResult<Option<String>> {
        if path == "usagi_shim/core.lua" {
            return Ok(Some(CORE_LUA.to_string()));
        }
        if let Some(rest) = path.strip_prefix("usagi_shim/domains/") {
            let name = rest.strip_suffix(".lua").unwrap_or(rest);
            if let Some((_, src)) = DOMAINS.iter().find(|(n, _)| *n == name) {
                return Ok(Some(src.to_string()));
            }
        }
        Ok(None)
    })?;
    lua.load(
        r#"
love = {
  system = { getOS = function() return "Linux" end },
  filesystem = { read = function(path) return __test_read(path) end },
}
"#,
    )
    .exec()?;
    lua.globals().set("__test_read", read)?;
    Ok(())
}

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

// ─── P1: the split package mirrors the monolith ─────────────────────────────

/// Boots the split package in one VM: compat in, love stub, registry env,
/// core executed under it (which loads every canonical domain file).
fn boot_split(lua: &Lua) -> LuaResult<LuaTable> {
    love_stub(lua)?;
    install_compat(lua)?;
    let registry: LuaTable = lua
        .load("return setmetatable({}, { __index = _G })")
        .eval()?;
    let domains = lua.create_table()?;
    registry.set("__domains", domains)?;
    lua.load(CORE_LUA)
        .set_environment(registry.clone())
        .exec()?;
    Ok(registry)
}

#[test]
fn core_compiles_and_default_packed_order_lists_every_domain() {
    let lua = new_lua();
    love_stub(&lua).unwrap();
    // Compile-only pass over every canonical file under this flavor.
    lua.load(CORE_LUA).into_function().unwrap();
    lua.load(INIT_LUA).into_function().unwrap();
    for (name, src) in DOMAINS {
        lua.load(*src)
            .into_function()
            .map_err(|e| panic!("domain {name} failed to compile: {e}"))
            .unwrap();
    }
    // The canonical PACKED_ORDER is the whole domain set in monolith order.
    let names: Vec<String> = DOMAINS.iter().map(|(n, _)| n.to_string()).collect();
    let line = CORE_LUA
        .lines()
        .find(|l| l.starts_with("local PACKED_ORDER = "))
        .expect("core.lua must carry the packer-rewritten PACKED_ORDER line");
    for name in &names {
        assert!(
            line.contains(&format!("\"{name}\"")),
            "PACKED_ORDER lists {name}"
        );
    }
    // The packer's rewrite anchor is stable text (P3 depends on it).
    assert!(
        CORE_LUA.contains("local PACKED_ORDER = {"),
        "the anchor line shape P3 regex-rewrites"
    );
    // The bootstrap expects core.lua at the packed relative path.
    assert!(
        INIT_LUA.contains("usagi_shim/core.lua"),
        "init.lua reads usagi_shim/core.lua"
    );
}

#[test]
fn split_package_installs_every_domain_and_global() {
    let lua = new_lua();
    let registry = boot_split(&lua).unwrap();
    let domains: LuaTable = registry.get("__domains").unwrap();
    let mut count = 0usize;
    for pair in domains.pairs::<String, LuaTable>() {
        let (name, export) = pair.unwrap();
        count += 1;
        // The global surface mirrors the packed set (docs/0114).
        let g: LuaTable = lua.globals().get(name.as_str()).unwrap();
        let _ = g.raw_len(); // exists
        let _ = export; // registry export registered
    }
    assert_eq!(count, DOMAINS.len(), "all 20 domains registered");
    // The wiring read surface: pre-seeded slots resolve.
    let efx: LuaTable = registry.get("efx").unwrap();
    for (k, v) in [
        ("hitstop_left", 0.0),
        ("shake_left", 0.0),
        ("shake_total", 0.0),
        ("shake_intensity", 0.0),
        ("flash_left", 0.0),
        ("flash_total", 0.0),
        ("flash_color", 0.0),
        ("slow_mo_left", 0.0),
        ("slow_mo_scale", 1.0),
    ] {
        let got: f64 = efx.get(k).unwrap();
        assert_eq!(got, v, "efx.{k} pre-seed matches the monolith initializer");
    }
    let usagi_tbl: LuaTable = registry.get("usagi").unwrap();
    let w: f64 = usagi_tbl.get("GAME_W").unwrap();
    assert_eq!(w, 320.0, "usagi.GAME_W default (the engine's)");
}

#[test]
fn split_surface_mirrors_the_monolith_exactly() {
    let lua = new_lua();
    love_stub(&lua).unwrap();
    install_compat(&lua).unwrap();

    // Oracle: run the v2.18 monolith under plain _G and capture its global
    // domain tables.
    lua.load(LEGACY_LUA).exec().unwrap();
    lua.load(
        r#"
__oracle = {}
for _, name in ipairs({
  "gfx", "input", "usagi", "util", "sfx", "music", "effect", "timer",
  "tween", "anim", "camera", "audio", "rng", "tile", "nav", "physics",
  "spatial", "draw", "preload", "i18n",
}) do
  __oracle[name] = _G[name]
  _G[name] = nil
end
"#,
    )
    .exec()
    .unwrap();

    // Split: boot the package in the same VM (the registry env falls back
    // to _G, so wiping the captured globals is what keeps the two loads
    // from seeing each other).
    let registry = boot_split(&lua).unwrap();
    lua.globals().set("__split_registry", registry).unwrap();

    // Deep-compare per domain: same keys, same types, same non-function
    // values (recursively). Functions compare by name presence only.
    let result: LuaTable = lua
        .load(
            r#"
local function diff(a, b, path, out)
  for k, va in pairs(a) do
    local vb = b[k]
    local p = path .. "." .. tostring(k)
    if vb == nil then
      out[#out + 1] = p .. ": missing in split"
    elseif type(va) ~= type(vb) then
      out[#out + 1] = p .. ": type " .. type(va) .. " vs " .. type(vb)
    elseif type(va) == "table" then
      diff(va, vb, p, out)
    elseif type(va) ~= "function" and va ~= vb then
      out[#out + 1] = p .. ": value " .. tostring(va) .. " vs " .. tostring(vb)
    end
  end
  for k in pairs(b) do
    if a[k] == nil then
      out[#out + 1] = path .. "." .. tostring(k) .. ": extra in split"
    end
  end
  return out
end
local out = {}
for _, name in ipairs({
  "gfx", "input", "usagi", "util", "sfx", "music", "effect", "timer",
  "tween", "anim", "camera", "audio", "rng", "tile", "nav", "physics",
  "spatial", "draw", "preload", "i18n",
}) do
  local a, b = __oracle[name], _G[name]
  assert(type(a) == "table", "oracle " .. name .. " missing")
  assert(type(b) == "table", "split " .. name .. " missing")
  diff(a, b, name, out)
end
return out
"#,
        )
        .eval()
        .unwrap();

    let mut mismatches = Vec::new();
    for pair in result.pairs::<usize, String>() {
        let (_, m) = pair.unwrap();
        mismatches.push(m);
    }
    assert!(
        mismatches.is_empty(),
        "split surface diverges from the v2.18 oracle:\n  {}",
        mismatches.join("\n  ")
    );
}

#[test]
fn wiring_is_loadable_and_love_callbacks_take_over() {
    let lua = new_lua();
    boot_split(&lua).unwrap();
    // Boot installs load/update/draw/resize; the seven chained input
    // handlers install when love.load runs (v2.18 semantics, preserved).
    let boot: LuaTable = lua
        .load(
            r#"
local boot = {}
for _, n in ipairs({ "load", "update", "draw", "resize" }) do
  boot[n] = type(love[n]) == "function"
end
return boot
"#,
        )
        .eval()
        .unwrap();
    for k in ["load", "update", "draw", "resize"] {
        let v: bool = boot.get(k).unwrap();
        assert!(v, "love.{k} must be wired at boot");
    }

    // Run love.load headlessly: the stub provides the filesystem/window
    // surface the wiring touches, nothing else. The chained handlers must
    // land, and the shim-owned per-frame state must reset cleanly.
    lua.load(
        r#"
love.filesystem.getInfo = function() return nil end
love.filesystem.setIdentity = function() end
love.window = { setTitle = function() end,
  getDesktopDimensions = function() return 1920, 1080 end,
  setMode = function() end }
love.graphics = {
  setDefaultFilter = function() end,
  setLineStyle = function() end,
  getDimensions = function() return 320, 180 end,
  getFont = function() return { setFilter = function() end } end,
  newCanvas = function() return { setFilter = function() end } end,
}
love.joystick = { getJoysticks = function() return {} end }
love.load()
"#,
    )
    .exec()
    .unwrap();
    let chained: LuaTable = lua
        .load(
            r#"
local chained = {}
for _, n in ipairs({ "keypressed", "keyreleased", "gamepadpressed",
  "gamepadreleased", "touchpressed", "touchmoved", "touchreleased" }) do
  chained[n] = type(love[n]) == "function"
end
return chained
"#,
        )
        .eval()
        .unwrap();
    for k in [
        "keypressed",
        "keyreleased",
        "gamepadpressed",
        "gamepadreleased",
        "touchpressed",
        "touchmoved",
        "touchreleased",
    ] {
        let v: bool = chained.get(k).unwrap();
        assert!(v, "love.{k} must be chained after love.load");
    }
}

// ─── P1: byte-lineage of the domain extracts ────────────────────────────────

/// The three documented departures of the split (docs/0114 P1: "extract-
/// verbatim, not rewrite"):
/// 1. `local function f`  -> `function f`
/// 2. `local x = ...`     -> `x = ...`
/// 3. `local x` (forward) -> `-- x ... -- registry slot (assigned later)`
///
/// Everything else must be a byte-identical monolith line (or a footer /
/// comment line the splitter appends).
#[test]
fn domain_bodies_are_verbatim_extracts_of_the_monolith() {
    use std::collections::HashSet;
    let mono: HashSet<&str> = LEGACY_LUA.lines().collect();
    for (name, src) in DOMAINS {
        // Drop the generated registration footer.
        let body = match src.split_once("\nreturn {") {
            Some((b, _)) => b,
            None => panic!("domain {name} lacks the registration footer"),
        };
        let mut bad = Vec::new();
        for (i, line) in body.lines().enumerate() {
            if mono.contains(line) {
                continue;
            }
            // Transform shapes 1 and 2: the domain line is the monolith
            // line with `local ` dropped, so re-prepend and look it up.
            let mut buf = String::with_capacity(line.len() + 6);
            buf.push_str("local ");
            buf.push_str(line);
            if mono.contains(buf.as_str()) {
                continue;
            }
            if line.starts_with("--") || line.trim().is_empty() {
                continue;
            }
            bad.push(format!("  {}:{}: {line}", name, i + 1));
        }
        assert!(
            bad.is_empty(),
            "domain {name} carries lines with no monolith lineage:\n{}",
            bad.join("\n")
        );
    }
}

#[test]
fn do_block_domains_publish_their_global_inside_the_block() {
    // draw / preload / i18n ship verbatim inside do...end blocks; their
    // `_G.X = X` publish must stay INSIDE the block (before its `end`), so
    // the footer can bridge the published global into the registry.
    for (name, expected_publish) in [
        ("draw", "_G.draw = draw"),
        ("preload", "_G.preload = preload"),
        ("i18n", "_G.i18n = i18n"),
    ] {
        let (name, src) = DOMAINS.iter().find(|(n, _)| *n == name).unwrap();
        let footer_split = src.split_once("\nreturn {").unwrap().0;
        let idx = footer_split
            .rfind(expected_publish)
            .unwrap_or_else(|| panic!("{name} must publish {expected_publish}"));
        let after = &footer_split[idx + expected_publish.len()..];
        let block_end = after.find("end").expect("do-block end after publish");
        let straggler = after[..block_end]
            .lines()
            .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--"));
        assert!(
            !straggler,
            "{name}: the _G publish must be the block's last statement"
        );
    }
}

#[test]
fn conf_lua_is_present_for_the_love2d_target() {
    // The packer ships conf.lua at the project root (0114 packing assets).
    assert!(CONF_LUA.contains("love.conf"), "conf.lua shapes love.conf");
}
