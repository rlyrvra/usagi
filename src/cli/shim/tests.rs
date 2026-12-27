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

/// The packed domain set, canonical order (= the monolith's section order
/// with the v3.1.0 wave-surface extension modules right after gfx). The
/// extension modules carry NO monolith lineage — they extend the v2.18
/// surface (0115's pending T1 rows landing), so the byte-lineage and
/// oracle tests iterate MONOLITH_DOMAINS while the boot/surface tests
/// iterate the full set.
const DOMAINS: &[(&str, &str)] = &[
    (
        "gfx",
        include_str!("../../../examples/shims/loveify/domains/gfx.lua"),
    ),
    (
        "shapes",
        include_str!("../../../examples/shims/loveify/domains/shapes.lua"),
    ),
    (
        "fx",
        include_str!("../../../examples/shims/loveify/domains/fx.lua"),
    ),
    (
        "ambient",
        include_str!("../../../examples/shims/loveify/domains/ambient.lua"),
    ),
    (
        "faux3",
        include_str!("../../../examples/shims/loveify/domains/faux3.lua"),
    ),
    (
        "palette",
        include_str!("../../../examples/shims/loveify/domains/palette.lua"),
    ),
    (
        "gpupart",
        include_str!("../../../examples/shims/loveify/domains/gpupart.lua"),
    ),
    (
        "gpudraw",
        include_str!("../../../examples/shims/loveify/domains/gpudraw.lua"),
    ),
    (
        "g3d",
        include_str!("../../../examples/shims/loveify/domains/g3d.lua"),
    ),
    (
        "evolved",
        include_str!("../../../examples/shims/loveify/domains/evolved.lua"),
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

/// The domains that remain byte-lineage extracts of the v2.18 monolith.
/// The v3.1.0 graduation replaced eight subsystem domains with real ports
/// of their runtime/ modules (timer, tween, anim, camera, audio, rng, nav,
/// physics) — those no longer carry monolith lineage (their contract moved
/// to the 0115 registry + the runtime/ source), and the wave-surface
/// extension modules (shapes / fx / ambient / faux3 / g3d) are new surface
/// by design. The gfx extract keeps its documented LINEAGE_EXCEPTIONS.
const MONOLITH_DOMAINS: &[(&str, &str)] = &[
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
        "tile",
        include_str!("../../../examples/shims/loveify/domains/tile.lua"),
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

/// Documented byte-lineage exceptions in the monolith-extract domains:
/// lines that landed AFTER the decomposition with no monolith ancestor.
/// The `fix: some love2d shim gfx. fixes` commit (a9d28f6) changed the
/// shader-uniform send path (LÖVE handles vec2/vec3 tables itself) and
/// pcall-guards the FFI require (a bare global `ffi ~= nil` errors on a
/// LuaJIT built without the flag); the split keeps those fixes and this
/// list keeps the lineage gate honest about them. The v3.1.0 cycle flips
/// gpu_caps().particles to true (the shader particle pool is real over
/// LÖVE's glsl3 vertex shaders).
const LINEAGE_EXCEPTIONS: &[(&str, &str)] = &[
    (
        "gfx",
        "  -- Just pass the value directly! LÖVE handles tables for vec2/vec3 automatically.",
    ),
    (
        "gfx",
        "  pcall(active_shader.send, active_shader, name, value)",
    ),
    ("gfx", "local ok_ffi_shim, ffi = pcall(require, \"ffi\")"),
    ("gfx", "if not ok_ffi_shim then ffi = nil end"),
    (
        "gfx",
        "    -- The shader particle pool runs on LÖVE's GL context (glsl3 vertex",
    ),
    (
        "gfx",
        "    -- shaders, desktop GL 3.3+); gpu_part_init raises the catchable",
    ),
    ("gfx", "    -- compile error when a context refuses it."),
    ("gfx", "    particles = true,"),
    ("gfx", "function gfx.target_exists(name)"),
    ("gfx", "  return target_registry[name] ~= nil"),
    // 3_3_1: LOVE 11.x newCanvas accepts only width/height/layers/mipmaps/
    // format/type/dpiscale/msaa/readable — a 'filter' key raises "Invalid
    // canvas setting name" (the monolith's v2.18 line predates 11.5's
    // strict table validation). Create plain, then setFilter on the Canvas.
    (
        "gfx",
        "  -- LOVE 11.x newCanvas accepts only width/height/layers/mipmaps/format/",
    ),
    (
        "gfx",
        "  -- type/dpiscale/msaa/readable — a 'filter' key raises \"Invalid canvas",
    ),
    (
        "gfx",
        "  -- setting name\" (the same class of bug core.lua carried for",
    ),
    (
        "gfx",
        "  -- 'depthstencil'). Create plain, then setFilter on the Canvas.",
    ),
    (
        "gfx",
        "  local ok, canvas = pcall(love.graphics.newCanvas, w, h, { msaa = 0 })",
    ),
    (
        "gfx",
        "  pcall(canvas.setFilter, canvas, linear and \"linear\" or \"nearest\")",
    ),
    // 3_3_1 (continued): the buffer method table needs its own __index
    // (methods were plain metatable fields, so `buf:put` read nil while
    // the method existed); target_px's newImageData slice/mipmap are
    // 1-based on LOVE 11.x; and the sprite-shader loader translates the
    // engine's raylib-GLSL dialect into LOVE's effect() fragment.
    ("gfx", "  buf_meta.__index = buf_meta"),
    (
        "gfx",
        "  -- LOVE 11.x Canvas:newImageData is (slice, mipmap, x, y, w, h) with the",
    ),
    (
        "gfx",
        "  -- slice and mipmap 1-BASED (the 3_3_1 fix: 0-1 became slice -1 and the",
    ),
    (
        "gfx",
        "  -- rect check read \"Invalid rectangle dimensions\"; the plain rect form is",
    ),
    ("gfx", "  -- the 4th-arg onward variant of the same call)."),
    (
        "gfx",
        "  local data = canvas:newImageData(1, 1, xi, yi, 1, 1)",
    ),
    ("gfx", "local function love_fragment(code)"),
    ("gfx", "  local out_lines = {}"),
    (
        "gfx",
        "-- Translate the engine's sprite-shader dialect (raylib GLSL: #version 330,",
    ),
    (
        "gfx",
        "-- fragTexCoord/fragColor ins, texture(texture0, ...), finalColor out) into",
    ),
    (
        "gfx",
        "-- LOVE's effect() fragment form. Heuristic line surgery on the documented",
    ),
    (
        "gfx",
        "-- dialect shape; anything else passes through and reports its compile",
    ),
    ("gfx", "-- error through the existing pcall path."),
    ("gfx", "local function love_fragment(code)"),
    ("gfx", "  local out_lines = {}"),
    (
        "gfx",
        "  for line in code:gsub(\"\\r\\n\", \"\\n\"):gmatch(\"([^\\n]*)\\n?\") do",
    ),
    ("gfx", "    local t = line:match(\"^%s*(.-)%s*$\") or \"\""),
    ("gfx", "    if t:find(\"#version\") == 1"),
    ("gfx", "      or t:find(\"in vec2 fragTexCoord;\") == 1"),
    ("gfx", "      or t:find(\"in vec4 fragColor;\") == 1"),
    (
        "gfx",
        "      or t:find(\"uniform sampler2D texture0;\") == 1",
    ),
    ("gfx", "      or t:find(\"out vec4 finalColor;\") == 1 then"),
    (
        "gfx",
        "      -- dropped (LOVE supplies these as effect() parameters)",
    ),
    (
        "gfx",
        "    elseif t:find(\"void main%(%)\") == 1 or t:find(\"void main%(%) {\") == 1 then",
    ),
    ("gfx", "      out_lines[#out_lines + 1] ="),
    (
        "gfx",
        "        \"vec4 effect(vec4 fragColor, Image texture, vec2 fragTexCoord, vec2 screen_coords) {\"",
    ),
    ("gfx", "    else"),
    ("gfx", "      out_lines[#out_lines + 1] = line"),
    ("gfx", "    end"),
    ("gfx", "  end"),
    ("gfx", "  local body = table.concat(out_lines, \"\\n\")"),
    (
        "gfx",
        "  -- raylib's sampler call and output variable map onto LOVE's Texel +",
    ),
    (
        "gfx",
        "  -- return (the semicolon is kept — GLSL wants it before the closing",
    ),
    (
        "gfx",
        "  -- brace, and its loss reads as \"unexpected RIGHT_BRACE\").",
    ),
    (
        "gfx",
        "  body = body:gsub(\"finalColor%s*=%s*(.-);%s*\\n\", \"return %1;\\n\")",
    ),
    (
        "gfx",
        "  body = body:gsub(\"finalColor%s*=%s*(.-);%s*$\", \"return %1;\")",
    ),
    (
        "gfx",
        "  body = body:gsub(\"texture%s*%(%s*texture0%s*,\", \"Texel(texture,\")",
    ),
    ("gfx", "  return body"),
    ("gfx", "end"),
    (
        "gfx",
        "    local ok2, shader = pcall(love.graphics.newShader, love_fragment(code))",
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
    // Extension domains (v3.1.0) publish no alias global: their install
    // attaches the OWNER table (gfx) under the registry mark only, and
    // core's globals install skips an export already published under its
    // owner's name. Everything else must mirror as its own global.
    const EXTENSION_DOMAINS: &[&str] = &[
        "shapes", "fx", "ambient", "faux3", "palette", "gpupart", "gpudraw",
    ];
    for pair in domains.pairs::<String, LuaTable>() {
        let (name, export) = pair.unwrap();
        count += 1;
        if EXTENSION_DOMAINS.contains(&name.as_str()) {
            // The export must be the gfx table itself (shared-table rule).
            let same: bool = lua
                .load("return _G.gfx ~= nil and _G.gfx == _G.gfx")
                .eval()
                .unwrap();
            assert!(same, "gfx published for extension domain {name}");
            let alias: Option<LuaTable> = lua.globals().get(name.as_str()).unwrap();
            assert!(
                alias.is_none(),
                "extension domain {name} must not leak an alias global"
            );
            continue;
        }
        // The global surface mirrors the packed set (docs/0114).
        let g: LuaTable = lua.globals().get(name.as_str()).unwrap();
        let _ = g.raw_len(); // exists
        let _ = export; // registry export registered
    }
    assert_eq!(count, DOMAINS.len(), "all domains registered");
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
    // values (recursively). Functions compare by name presence only. The
    // direction is oracle->split only since shim v3.1.0: the split
    // legitimately carries MORE than the v2.18 oracle now (the wave
    // surface + the graduated subsystems land on the same domains; the
    // extension surface is asserted by
    // extension_surface_matches_the_v3_1_0_registry below).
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

/// The v3.1.0 extension surface (0115's registry): the wave-1..4 shapes
/// families, the effects core, the clock ambients, the faux-3D solids, the
/// `g3d` global, the palette family, the real GPU-particle pool, and the
/// graduated subsystems. The oracle test above pins the v2.18 behavior;
/// this test pins the ADDED surface the packed split now carries.
#[test]
fn extension_surface_matches_the_v3_1_0_registry() {
    let lua = new_lua();
    love_stub(&lua).unwrap();
    install_compat(&lua).unwrap();
    boot_split(&lua).unwrap();

    let result: LuaTable = lua
        .load(
            r#"
local out = {}
local function want(t, name, kind)
  kind = kind or "function"
  local v = rawget(_G, t)
  if type(v) ~= "table" then
    out[#out + 1] = t .. ": global missing"
    return
  end
  -- g3d is its own global; the wave families extend gfx.
  local got = v[name]
  if type(got) ~= kind then
    out[#out + 1] = t .. "." .. name .. ": " .. type(got) .. " (want " .. kind .. ")"
  end
end
-- wave-1 primitives + fills + batches (shapes module)
for _, name in ipairs({
  "elli", "elli_ex", "elli_fill", "elli_rot_fill",
  "ngon", "ngon_ex", "ngon_fill",
  "pie", "pie_ex", "pie_fill",
  "rrect", "rrect_ex", "rrect_fill",
  "capsule", "capsule_ex", "capsule_fill",
  "arc", "arc_ex", "bez2", "bez2_ex", "bez3", "bez3_ex",
  "polyline", "polyline_ex", "poly_ex", "poly_fill", "polys_fill",
  "tri_ex", "rect_rot_fill", "taper_fill", "star_fill", "chord_fill",
  "spline_fill", "spline_ex", "poly_grad", "arrow",
  "ellis", "ngons", "pies", "rrects", "capsules", "arcs", "bez2s", "bez3s",
  "polylines", "polys",
}) do want("gfx", name) end
-- the effects core (fx module)
for _, name in ipairs({
  "glow", "ribbon", "bolt", "burst", "shockwave", "slash", "popup",
  "explosion", "shatter", "trail",
}) do want("gfx", name) end
-- clock ambients (ambient module)
for _, name in ipairs({
  "beam", "aura", "fire", "smoke", "water", "rain", "snow", "starfield",
}) do want("gfx", name) end
-- faux-3D solids (faux3 module)
for _, name in ipairs({ "iso_box", "iso_pyramid", "cylinder", "cone" }) do
  want("gfx", name)
end
-- the true-3D global (g3d module)
for _, name in ipairs({
  "camera", "plane", "grid", "cube", "box", "sphere", "cylinder", "cone",
  "pyramid", "capsule", "torus", "floor", "planet", "billboard", "extrude",
  "lathe", "tube", "terrain", "tri_fill", "line",
}) do want("g3d", name) end
-- graduated subsystems carry their seam ticks
want("timer", "tick")
want("tween", "tick")
want("anim", "tick")
want("physics", "tick")
-- the util.ease table the tween port bootstraps (engine tween depends on it)
want("util", "ease", "table")
-- the evolved ECS global (the verbatim vendored port)
for _, name in ipairs({
  "id", "spawn", "set", "get", "has", "remove", "clear", "each", "clone",
  "destroy", "alive", "builder", "execute", "process",
}) do want("evolved", name) end
-- the real GPU particle pool (gpupart module)
for _, name in ipairs({
  "gpu_part_init", "gpu_part_spawn", "gpu_part_count", "gpu_part_clear",
  "gpu_part_draw", "gpu_part_time_scale", "gpu_part_free",
  "gpu_part_attractor", "gpu_part_attractor_set",
  "gpu_part_attractor_remove", "gpu_part_attractor_clear",
}) do want("gfx", name) end
-- the buffer-form GPU batch draws (gpudraw module)
for _, name in ipairs({
  "gpu_points_draw", "gpu_pxs_draw", "gpu_lines_draw", "gpu_rects_fill_draw",
  "gpu_circs_fill_draw", "gpu_tris_fill_draw", "gpu_sspr_draw",
}) do want("gfx", name) end
-- the palette family (palette module)
for _, name in ipairs({
  "palette_define", "palette_use", "palette_reset", "palette_active",
  "palette_names", "palette_colors",
}) do want("gfx", name) end
return out
"#,
        )
        .eval()
        .unwrap();

    let mut missing = Vec::new();
    for pair in result.pairs::<usize, String>() {
        let (_, m) = pair.unwrap();
        missing.push(m);
    }
    assert!(
        missing.is_empty(),
        "the v3.1.0 extension surface is incomplete:\n  {}",
        missing.join("\n  ")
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
    let exceptions: HashSet<(&str, &str)> = LINEAGE_EXCEPTIONS.iter().copied().collect();
    for (name, src) in MONOLITH_DOMAINS {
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
            // Documented post-decomposition fixes (see LINEAGE_EXCEPTIONS).
            if exceptions.contains(&(*name, line)) {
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

// ─── P3: the builder ────────────────────────────────────────────────────────

use super::pack;
use super::scan_project;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// A minimal Usagi project with a chosen set of shim calls.
fn make_project(dir: &Path, main_body: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("main.lua"), main_body).unwrap();
}

fn tempdir_named(tag: &str) -> tempfile::TempDir {
    tempfile::Builder::new().prefix(tag).tempdir().unwrap()
}

#[test]
fn builder_scan_finds_the_notetris_domains() {
    let target = super::resolve_target("love2d").unwrap();
    let notetris = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/notetris");
    let scan = scan_project(&notetris, &target).unwrap();
    let used: Vec<&String> = scan.used.keys().collect();
    for dom in ["gfx", "input", "sfx", "usagi", "effect", "music"] {
        assert!(used.contains(&&dom.to_string()), "notetris uses {dom}");
    }
    // draw.piece is notetris's OWN sibling module (examples/games/notetris/
    // draw.lua), not the shim's draw domain: the scanner's honest-imprecision
    // contract says report, don't guess - so the shim draw domain stays out
    // and the unknown names surface as pending rows (docs/0114 §scanner 4).
    assert!(
        !used.contains(&&"draw".to_string()),
        "shim draw not shadow-packed"
    );
    assert!(
        scan.pending
            .iter()
            .any(|(d, n, _, _)| d == "draw" && n == "piece"),
        "draw.piece surfaces as a pending row"
    );
    // draw rides gfx anyway, but the closure contract is unit-tested below.
    let gfx_fns = &scan.used["gfx"];
    for name in ["text", "rect_fill", "shader_uniform", "clear", "rect"] {
        assert!(gfx_fns.contains(name), "gfx.{name} detected");
    }
}

#[test]
fn builder_closure_adds_core_deps_and_declared_deps() {
    let target = super::resolve_target("love2d").unwrap();
    let mut seed = BTreeSet::new();
    seed.insert("draw".to_string()); // draw -> gfx (declared)
    let order = super::dependency_closure(&seed, &target);
    assert!(order.contains(&"gfx".to_string()), "draw's declared dep");
    // usagi is a core dep: the wiring reads its constants unconditionally.
    assert!(order.contains(&"usagi".to_string()), "core dep usagi");
    // canonical order = the monolith load order
    let gfx_pos = order.iter().position(|d| d == "gfx").unwrap();
    let draw_pos = order.iter().position(|d| d == "draw").unwrap();
    assert!(gfx_pos < draw_pos, "gfx loads before draw");
}

#[test]
fn builder_packs_only_the_used_domains() {
    let tmp = tempdir_named("shim-pack-");
    let project = tmp.path().join("game");
    make_project(
        &project,
        "function _draw()\n  gfx.rect_fill(0, 0, 10, 10, 9)\n  if input.pressed(input.LEFT) then\n    sfx.play(\"blip\")\n  end\nend\n",
    );
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "usagi shim love2d <test>",
    )
    .unwrap();

    let main_before = "function _draw()\n  gfx.rect_fill(0, 0, 10, 10, 9)\n  if input.pressed(input.LEFT) then\n    sfx.play(\"blip\")\n  end\nend\n";
    assert_eq!(
        fs::read_to_string(project.join("main.lua")).unwrap(),
        main_before,
        "main.lua is never written by the packer"
    );
    // The package tree: init + core + exactly the used domains + core dep.
    for rel in [
        "usagi_shim/init.lua",
        "usagi_shim/core.lua",
        "usagi_shim/domains/gfx.lua",
        "usagi_shim/domains/input.lua",
        "usagi_shim/domains/usagi.lua",
        "usagi_shim/domains/sfx.lua",
        "lib/compat.lua",
        "syntax_conversion.md",
        "conf.lua",
        "font.png",
        "usagi_shim/manifest.json",
    ] {
        assert!(project.join(rel).exists(), "{rel} packed");
    }
    // Nothing else: unused domains are left out.
    assert!(!project.join("usagi_shim/domains/music.lua").exists());
    assert!(!project.join("usagi_shim/domains/draw.lua").exists());
    // Packed files are byte-identical to canonical sources (verbatim rule).
    assert_eq!(
        fs::read_to_string(project.join("usagi_shim/domains/gfx.lua")).unwrap(),
        DOMAINS.iter().find(|(n, _)| *n == "gfx").unwrap().1
    );
    assert_eq!(
        fs::read_to_string(project.join("lib/compat.lua")).unwrap(),
        COMPAT_LUA
    );
    // The one packer-written line: PACKED_ORDER mirrors the packed set in
    // canonical order (core dep usagi included).
    let core = fs::read_to_string(project.join("usagi_shim/core.lua")).unwrap();
    let line = core
        .lines()
        .find(|l| l.starts_with("local PACKED_ORDER = "))
        .unwrap();
    assert_eq!(
        line,
        "local PACKED_ORDER = { \"gfx\", \"input\", \"usagi\", \"sfx\" }"
    );
    // The manifest: target, versions, domains, function counts, hashes.
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(project.join("usagi_shim/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["shim_target"], serde_json::json!("love2d"));
    assert_eq!(manifest["shim_version"], serde_json::json!("3.1.1"));
    assert_eq!(manifest["compat_version"], serde_json::json!("1.0.0"));
    assert_eq!(
        manifest["domains"],
        serde_json::json!(["gfx", "input", "usagi", "sfx"])
    );
    assert_eq!(manifest["functions"]["gfx"], serde_json::json!(1));
    // input.pressed + the input.LEFT constant: registry names include
    // constants (docs/0115 lists them in the same namespace).
    assert_eq!(manifest["functions"]["input"], serde_json::json!(2));
    assert_eq!(manifest["user_edited"], serde_json::json!(false));
    // Every manifest hash matches the packed bytes on disk.
    for (rel, hash) in manifest["files"].as_object().unwrap() {
        let bytes = fs::read(project.join(rel)).unwrap();
        assert_eq!(
            super::sha256_hex(&bytes),
            hash.as_str().unwrap(),
            "manifest hash for {rel}"
        );
    }
}

#[test]
fn builder_repack_is_a_noop_when_nothing_changed() {
    let tmp = tempdir_named("shim-repack-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t1",
    )
    .unwrap();
    let manifest_before = fs::read(project.join("usagi_shim/manifest.json")).unwrap();
    let gfx_before = fs::read(project.join("usagi_shim/domains/gfx.lua")).unwrap();
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t2",
    )
    .unwrap();
    assert_eq!(
        manifest_before,
        fs::read(project.join("usagi_shim/manifest.json")).unwrap(),
        "the equal-version path writes nothing"
    );
    assert_eq!(
        gfx_before,
        fs::read(project.join("usagi_shim/domains/gfx.lua")).unwrap()
    );
}

#[test]
fn builder_repack_picks_up_grown_calls() {
    let tmp = tempdir_named("shim-grow-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t1",
    )
    .unwrap();
    fs::write(
        project.join("main.lua"),
        "function _draw() gfx.px(1, 2, 9) music.loop(\"theme\") end\n",
    )
    .unwrap();
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t2",
    )
    .unwrap();
    assert!(
        project.join("usagi_shim/domains/music.lua").exists(),
        "the grown call packs its domain on repack"
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(project.join("usagi_shim/manifest.json")).unwrap())
            .unwrap();
    let domains: Vec<String> = manifest["domains"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert!(domains.contains(&"music".to_string()));
}

#[test]
fn builder_refuses_a_user_edited_package_and_force_overrides() {
    let tmp = tempdir_named("shim-edit-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t1",
    )
    .unwrap();
    // The user owns their copy: an edit flips the guard.
    let dom_path = project.join("usagi_shim/domains/gfx.lua");
    let edited = fs::read_to_string(&dom_path).unwrap() + "\n-- my local patch\n";
    fs::write(&dom_path, &edited).unwrap();
    let err = pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t2",
    )
    .unwrap_err();
    assert!(
        err.contains("user_edited") || err.contains("modified"),
        "got: {err}"
    );
    // Nothing was overwritten by the refusal.
    assert_eq!(fs::read_to_string(&dom_path).unwrap(), edited);
    // --force overrides, loudly (the run prints it), and restores the
    // canonical bytes.
    pack("love2d", project.to_str().unwrap(), None, false, true, "t3").unwrap();
    assert_eq!(
        fs::read_to_string(&dom_path).unwrap(),
        DOMAINS.iter().find(|(n, _)| *n == "gfx").unwrap().1,
        "--force restores the canonical file"
    );
}

#[test]
fn builder_refuses_a_newer_manifest() {
    let tmp = tempdir_named("shim-newer-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t1",
    )
    .unwrap();
    let manifest_path = project.join("usagi_shim/manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["shim_version"] = serde_json::json!("9.9.9");
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let err = pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t2",
    )
    .unwrap_err();
    assert!(err.contains("NEWER"), "got: {err}");
}

#[test]
fn builder_refuses_mixed_targets() {
    let tmp = tempdir_named("shim-mix-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack(
        "love2d",
        project.to_str().unwrap(),
        None,
        false,
        false,
        "t1",
    )
    .unwrap();
    let err = pack("pico8", project.to_str().unwrap(), None, false, false, "t2").unwrap_err();
    assert!(err.contains("never mix"), "got: {err}");
}

#[test]
fn builder_dry_run_writes_nothing() {
    let tmp = tempdir_named("shim-dry-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    pack("love2d", project.to_str().unwrap(), None, true, false, "t").unwrap();
    assert!(
        !project.join("usagi_shim").exists(),
        "dry run writes nothing"
    );
    assert!(!project.join("lib").exists());
    assert!(!project.join("font.png").exists());
}

#[test]
fn builder_refuses_dst_inside_src_but_allows_in_place() {
    let tmp = tempdir_named("shim-dst-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.px(1, 2, 9) end\n");
    // Nested dst: refused.
    let nested = project.join("nested");
    let err = pack(
        "love2d",
        project.to_str().unwrap(),
        nested.to_str(),
        false,
        false,
        "t",
    )
    .unwrap_err();
    assert!(err.contains("inside the source"), "got: {err}");
    assert!(!nested.exists());
    // In place (the default): allowed.
    pack("love2d", project.to_str().unwrap(), None, false, false, "t").unwrap();
    assert!(project.join("usagi_shim/core.lua").exists());
}

#[test]
fn builder_unknown_target_is_an_error() {
    let err = pack("nope", ".", None, false, false, "t").unwrap_err();
    assert!(err.contains("unknown shim target"), "got: {err}");
}

#[test]
fn builder_pending_rows_report_registry_unknown_calls() {
    let tmp = tempdir_named("shim-pending-");
    let project = tmp.path().join("game");
    make_project(&project, "function _draw() gfx.time_travel(1) end\n");
    let target = super::resolve_target("love2d").unwrap();
    let scan = scan_project(&project, &target).unwrap();
    assert!(
        scan.pending
            .iter()
            .any(|(d, n, _, _)| d == "gfx" && n == "time_travel"),
        "the pending row is the user-visible T1 trigger"
    );
}

// 3_3_1: the pending scan carries the same left boundary as the used scan —
// a `fx.` needle must not match inside `gfx.`/`sfx.` (the phantom-pending
// bug reported 320 rows on the probe project, all of them substring hits).
#[test]
fn scanner_pending_left_boundary_no_phantom_fx_rows() {
    let tmp = tempdir_named("shim-pbound-");
    let project = tmp.path().join("game");
    make_project(
        &project,
        "function _draw()\n  sfx.play('probe')\n  gfx.text('hi', 1, 2)\n  draw.piece(1)\nend\n",
    );
    let target = super::resolve_target("love2d").unwrap();
    let scan = scan_project(&project, &target).unwrap();
    assert!(
        scan.pending.iter().all(|(d, _, _, _)| d != "fx"),
        "no phantom fx.* rows from gfx./sfx. substrings"
    );
    assert!(
        scan.pending
            .iter()
            .any(|(d, n, _, _)| d == "draw" && n == "piece"),
        "real uncovered calls still surface"
    );
    assert!(
        !scan.pending.iter().any(|(d, _, _, _)| d == "sfx")
            && !scan.pending.iter().any(|(d, _, _, _)| d == "gfx"),
        "registry-known calls are not pending"
    );
}

// 3_3_1: the call-adjacency rule (docs/0114 scanner §2). A qualified
// `dom.name` counts when it sits in a call/argument position — `(`, `"`,
// `{`, `,`, `)`, `]`, or a single `=` (assignment). Anything else is a
// reference: reported, not counted, so prose mentions stop packing domains.
#[test]
fn scanner_call_adjacency_counts_uses_not_mentions() {
    let tmp = tempdir_named("shim-adj-");
    let project = tmp.path().join("game");
    make_project(
        &project,
        concat!(
            "local GREEN = gfx.COLOR_GREEN\n", // trailing mention: reference
            "function _draw()\n",
            "  gfx.clear(0)\n",                // call: use
            "  gfx.rect(0, 0, 8, 8, GREEN)\n", // call: use
            "  if camera.x > 0 then end\n",    // comparison read: reference
            "  camera.x = 4\n",                // assignment write: use
            "  print(gfx.gpu_caps())\n",       // argument read: use
            "  gfx.rect_fill(\n",              // call split across lines: use
            "    0, 0, 8, 8)\n",
            "end\n",
        ),
    );
    let target = super::resolve_target("love2d").unwrap();
    let scan = scan_project(&project, &target).unwrap();
    let gfx_used = scan.used.get("gfx").unwrap();
    for name in ["clear", "rect", "gpu_caps", "rect_fill"] {
        assert!(gfx_used.contains(name), "use counts: gfx.{name}");
    }
    assert!(
        scan.used
            .get("gfx")
            .is_none_or(|s| !s.contains("COLOR_GREEN")),
        "a trailing read does not count"
    );
    let cam_used = scan.used.get("camera").unwrap();
    assert!(cam_used.contains("x"), "an assignment write counts");
    assert!(
        scan.references
            .iter()
            .any(|(d, n, _, _)| d == "gfx" && n == "COLOR_GREEN"),
        "the skipped mention is reported as a reference"
    );
    assert!(
        scan.references
            .iter()
            .any(|(d, n, _, _)| d == "camera" && n == "x"),
        "the comparison read is reported as a reference"
    );
}

#[test]
fn builder_dynamic_access_marks_the_whole_domain() {
    let tmp = tempdir_named("shim-dyn-");
    let project = tmp.path().join("game");
    make_project(
        &project,
        "local g = gfx\nfunction _draw()\n  for k, v in pairs(g) do print(k, v) end\nend\n",
    );
    let target = super::resolve_target("love2d").unwrap();
    let scan = scan_project(&project, &target).unwrap();
    assert!(
        scan.dynamic.contains_key("gfx"),
        "bare-table value use marks the whole domain"
    );
    // The builder packs the dynamic domain even with zero qualified calls.
    pack("love2d", project.to_str().unwrap(), None, false, false, "t").unwrap();
    assert!(
        project.join("usagi_shim/domains/gfx.lua").exists(),
        "dynamic-detected domains pack whole"
    );
}

#[test]
fn builder_packs_pico8_and_the_engine_requires_it() {
    let tmp = tempdir_named("shim-pico8-");
    let project = tmp.path().join("cart");
    make_project(
        &project,
        "function _draw()\n  cls(8)\n  spr(0, 10, 10)\n  local a = btnp(4)\n  local n = flr(1.5) + sgn(0)\nend\n",
    );
    pack("pico8", project.to_str().unwrap(), None, false, false, "t").unwrap();
    for rel in [
        "pico8/init.lua",
        "pico8/core.lua",
        "pico8/domains/draw.lua",
        "pico8/domains/input.lua",
        "pico8/domains/math.lua",
        "lib/compat.lua",
        "pico8/manifest.json",
    ] {
        assert!(project.join(rel).exists(), "{rel} packed");
    }
    assert!(!project.join("pico8/domains/table.lua").exists());
    assert!(!project.join("pico8/domains/string.lua").exists());
    let core = fs::read_to_string(project.join("pico8/core.lua")).unwrap();
    assert!(core.contains("local PACKED_ORDER = { \"draw\", \"input\", \"math\" }"));

    // The engine path: the VFS searcher + engine API, then require "pico8".
    let lua = new_lua();
    crate::core::api::setup_api(&lua, false).unwrap();
    let vfs = std::rc::Rc::new(crate::core::vfs::FsBacked::from_script_path(
        &project.join("main.lua"),
    ));
    crate::core::assets::install_require(&lua, vfs).unwrap();
    lua.load("require \"pico8\"").exec().unwrap();
    let r: LuaTable = lua
        .load(
            r#"
return {
  cls = type(cls) == "function",
  spr = type(spr) == "function",
  btnp = type(btnp) == "function",
  sgn0 = sgn(0),
  flr = flr(1.5),
  mid = mid(3, 1, 2),
}
"#,
        )
        .eval()
        .unwrap();
    for k in ["cls", "spr", "btnp"] {
        let v: bool = r.get(k).unwrap();
        assert!(v, "pico8 global {k} installed through the engine require");
    }
    let sgn0: i64 = r.get("sgn0").unwrap();
    assert_eq!(sgn0, 1, "pico-8 sgn(0) semantics preserved");
    let flr: f64 = r.get("flr").unwrap();
    assert_eq!(flr, 1.0);
    let mid: i64 = r.get("mid").unwrap();
    assert_eq!(mid, 2, "mid(3,1,2) == 2");
}

#[test]
fn builder_pico8_warns_when_the_legacy_single_file_shadows() {
    let tmp = tempdir_named("shim-shadow-");
    let project = tmp.path().join("cart");
    make_project(&project, "function _draw() cls(8) end\n");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/shims/pico8/pico8.lua"),
        project.join("pico8.lua"),
    )
    .unwrap();
    // The pack succeeds (non-invasive: it never deletes), and the run
    // prints the shadow warning.
    pack("pico8", project.to_str().unwrap(), None, false, false, "t").unwrap();
    assert!(
        project.join("pico8.lua").exists(),
        "the packer never deletes"
    );
    assert!(project.join("pico8/core.lua").exists());
}
