//! core/assets/tests.rs (v2.1)
//!
//! Script loading, the require searcher contract, and library volume state.
//! Audio/GPU paths need a device, so only the headless halves are covered.
//! 16 tests.
//!
//! `every_example_script_parses` asserts `examples/` exists relative to cwd:
//! run `cargo test` from the repo root.

use super::*;
use crate::core::preprocess::preprocess;
use crate::core::vfs::{FsBacked, VirtualFs};
use mlua::prelude::*;
use std::fs;
use std::rc::Rc;
use tempfile::TempDir;

#[test]
fn load_script_executes_and_sets_globals() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("t.lua");
    fs::write(&path, "x = 42\nfunction _init() y = 99 end").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    load_script(&lua, &vfs).unwrap();
    let x: i32 = lua.globals().get("x").unwrap();
    assert_eq!(x, 42);
    let init: LuaFunction = lua.globals().get("_init").unwrap();
    init.call::<()>(()).unwrap();
    let y: i32 = lua.globals().get("y").unwrap();
    assert_eq!(y, 99);
}

#[test]
fn load_script_applies_compound_op_preprocessor() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("ops.lua");
    fs::write(&path, "x = 0\nx += 1\nx += 2\ny = 10\ny *= 3\n").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    load_script(&lua, &vfs).unwrap();
    assert_eq!(lua.globals().get::<i32>("x").unwrap(), 3);
    assert_eq!(lua.globals().get::<i32>("y").unwrap(), 30);
}

#[test]
fn require_loader_applies_compound_op_preprocessor() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        "local m = require 'mod'; result = m.go()",
    )
    .unwrap();
    fs::write(
        root.join("mod.lua"),
        "local M = {}\nfunction M.go()\n  local n = 5\n  n += 7\n  return n\nend\nreturn M\n",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    assert_eq!(lua.globals().get::<i32>("result").unwrap(), 12);
}

/// Locks the searcher-side pre-compile in place. Returning the loader as a
/// Rust callback let a syntax error re-raise via `lua_error` across Rust
/// frames, which aborts on Windows MSVC. Passes on Mac/Linux either way, so
/// this test is the contract, not a platform-specific repro.
#[test]
fn require_with_syntax_error_in_module_returns_err_not_panic() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "require 'broken'").unwrap();
    fs::write(root.join("broken.lua"), "local x = }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    let err = load_script(&lua, vfs.as_ref())
        .expect_err("syntax error in required module must propagate as Err");
    let s = err.to_string();
    assert!(
        s.contains("broken"),
        "expected error to mention the failing module, got: {s}"
    );
}

#[test]
fn load_script_returns_err_on_syntax_error() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("broken.lua");
    fs::write(&path, "function _update(dt)").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    assert!(load_script(&lua, &vfs).is_err());
}

#[test]
fn load_script_returns_err_on_missing_file() {
    let lua = Lua::new();
    let vfs = FsBacked::from_script_path(std::path::Path::new("/does/not/exist.lua"));
    assert!(load_script(&lua, &vfs).is_err());
}

#[test]
fn every_example_script_parses() {
    let lua = Lua::new();
    let examples_dir = std::path::Path::new("examples");
    assert!(
        examples_dir.is_dir(),
        "examples/ missing; test must run from repo root"
    );
    for entry in fs::read_dir(examples_dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let main = path.join("main.lua");
            if main.is_file() {
                parse_ok(&lua, &main);
            }
        } else if path.extension().and_then(|s| s.to_str()) == Some("lua") {
            parse_ok(&lua, &path);
        }
    }
}

fn parse_ok(lua: &Lua, path: &std::path::Path) {
    let src = fs::read(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    // Examples may use compound operators; mirror the runtime's preprocess.
    let prepared = preprocess(&src);
    lua.load(prepared.as_slice())
        .set_name(path.to_str().unwrap())
        .into_function()
        .unwrap_or_else(|e| panic!("parse {path:?}: {e}"));
}

#[test]
fn require_resolves_module_from_vfs() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        "local m = require 'enemies'; result = m.count()",
    )
    .unwrap();
    fs::write(
        root.join("enemies.lua"),
        "local M = {}\nfunction M.count() return 7 end\nreturn M",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    assert_eq!(lua.globals().get::<i32>("result").unwrap(), 7);
}

#[test]
fn require_caches_module_across_calls() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(
        root.join("counter.lua"),
        "load_count = (load_count or 0) + 1\nreturn { n = load_count }",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    lua.load("local a = require 'counter'; local b = require 'counter'; same = a == b")
        .exec()
        .unwrap();
    assert!(lua.globals().get::<bool>("same").unwrap());
    assert_eq!(lua.globals().get::<i32>("load_count").unwrap(), 1);
}

#[test]
fn clear_user_modules_drops_vfs_entries_only() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(root.join("data.lua"), "return { v = 1 }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    lua.load("require 'data'; require 'string'").exec().unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    let loaded: LuaTable = lua
        .globals()
        .get::<LuaTable>("package")
        .unwrap()
        .get("loaded")
        .unwrap();
    assert!(loaded.get::<LuaValue>("data").unwrap().is_nil());
    assert!(!loaded.get::<LuaValue>("string").unwrap().is_nil());
}

#[test]
fn install_require_preserves_package_preload_searcher() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), "").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
    install_require(&lua, vfs).unwrap();
    lua.load(
        r#"
        package.preload["injected"] = function() return { tag = "preload" } end
        local m = require "injected"
        tag = m.tag
    "#,
    )
    .exec()
    .unwrap();
    assert_eq!(lua.globals().get::<String>("tag").unwrap(), "preload");
}

#[test]
fn require_unknown_module_errors_with_helpful_message() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), "").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
    install_require(&lua, vfs).unwrap();
    let err = lua
        .load("require 'nope'")
        .exec()
        .expect_err("require of missing module must error");
    assert!(
        err.to_string().contains("nope"),
        "expected module name in error, got: {err}"
    );
}

#[test]
fn sfx_library_default_volume_is_unity() {
    let lib = SfxLibrary::empty();
    assert_eq!(lib.volume, 1.0);
}

#[test]
fn sfx_library_set_volume_clamps_and_stores() {
    let mut lib = SfxLibrary::empty();
    lib.set_volume(0.4);
    assert!((lib.volume - 0.4).abs() < 1e-6);
    lib.set_volume(2.0);
    assert_eq!(lib.volume, 1.0);
    lib.set_volume(-0.5);
    assert_eq!(lib.volume, 0.0);
}

#[test]
fn music_library_default_volume_is_unity() {
    let lib = MusicLibrary::empty();
    assert_eq!(lib.volume, 1.0);
}

#[test]
fn music_library_set_volume_clamps_and_stores() {
    let mut lib = MusicLibrary::empty();
    lib.set_volume(0.6);
    assert!((lib.volume - 0.6).abs() < 1e-6);
    lib.set_volume(2.0);
    assert_eq!(lib.volume, 1.0);
    lib.set_volume(-1.0);
    assert_eq!(lib.volume, 0.0);
}

/// Boots a two-file project (main + enemy class module) the way the engine
/// does (install_require + load_script + _init), so reload tests can apply
/// an on-disk edit and run the same seam the dev session uses:
/// `clear_user_modules` + `load_script` (no `_init`).
///
/// Uses the engine's own VM factory (`new_lua` = full stdlib incl. `debug`),
/// matching production: the reload wrapper's merge is defined against
/// `debug.getmetatable` / `debug.setmetatable`.
fn boot_two_file_project(root: &std::path::Path, enemy_src: &str) -> (Lua, Rc<dyn VirtualFs>) {
    let lua = crate::core::lua::new_lua();
    fs::write(
        root.join("main.lua"),
        r#"
State = State or {}
-- Global on purpose so the harness can read the module table handle.
Enemy = require("enemy")
function _init()
  State.spawned = State.spawned or {}
  State.spawned[1] = Enemy.new(7)
end
"#,
    )
    .unwrap();
    fs::write(root.join("enemy.lua"), enemy_src).unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_init")
        .unwrap()
        .call::<()>(())
        .unwrap();
    (lua, vfs)
}

const ENEMY_V1: &str = r#"
local Enemy = {}
Enemy.__index = Enemy
Enemy.VERSION = "v1"
Enemy.LEGACY = "old"
Enemy.TUNING = { speed = 1, legacy = 2 }
function Enemy.new(x)
  local e = setmetatable({}, Enemy)
  e.hp = x
  return e
end
function Enemy:describe()
  return self.hp .. ":" .. Enemy.VERSION
end
return Enemy
"#;

/// The core live-reload contract: the old module table keeps its identity,
/// edited fields land on it, fields missing from the new chunk are removed,
/// nested tables are replaced (not merged), the old table adopts the new
/// metatable, and an object created before the save calls the edited method.
#[test]
fn reload_keeps_module_identity_and_merges_edits() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let (lua, vfs) = boot_two_file_project(root, ENEMY_V1);
    // Capture the pre-reload module table and prove the object works.
    let old_enemy: LuaTable = lua.globals().get("Enemy").unwrap();
    lua.globals().set("_old_enemy", old_enemy).unwrap();
    let described: String = lua
        .load("return State.spawned[1]:describe()")
        .eval()
        .unwrap();
    assert_eq!(described, "7:v1");

    // The developer saves an edited enemy.lua: version bumped, LEGACY and
    // TUNING.legacy removed, TUNING.speed changed, a field added, and the
    // module gains a metatable.
    fs::write(
        root.join("enemy.lua"),
        r#"
local Enemy = {}
Enemy.__index = Enemy
Enemy.VERSION = "v2"
Enemy.TUNING = { speed = 9 }
Enemy.EXTRA = "added"
function Enemy.new(x)
  local e = setmetatable({}, Enemy)
  e.hp = x
  return e
end
function Enemy:describe()
  return "edited " .. self.hp .. ":" .. Enemy.VERSION
end
return setmetatable(Enemy, { __usagi_v2 = true })
"#,
    )
    .unwrap();

    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();

    let check = |snippet: &str| -> bool {
        lua.load(snippet)
            .eval::<bool>()
            .unwrap_or_else(|e| panic!("{snippet}: {e}"))
    };
    assert!(
        check("return _old_enemy == Enemy and _old_enemy == package.loaded['enemy']"),
        "the old module table must keep its identity as require's result"
    );
    assert!(
        check("return Enemy.VERSION == 'v2'"),
        "edited field applied"
    );
    assert!(check("return Enemy.LEGACY == nil"), "removed field is gone");
    assert!(
        check("return Enemy.TUNING.speed == 9 and Enemy.TUNING.legacy == nil"),
        "nested tables are replaced, not merged"
    );
    assert!(
        check("return Enemy.EXTRA == 'added'"),
        "added field present"
    );
    assert!(
        check("return getmetatable(Enemy) ~= nil and getmetatable(Enemy).__usagi_v2 == true"),
        "the old table adopted the new metatable"
    );
    assert!(
        check("return State.spawned[1]:describe() == 'edited 7:v2'"),
        "an object created before the save calls the edited method"
    );
    assert!(
        check("return getmetatable(State.spawned[1]) == Enemy"),
        "the object's metatable is the merged module table"
    );
}

/// A module that stops returning a table is replaced wholesale and the
/// reload still succeeds (story: refactoring a module's shape doesn't wedge
/// the reload).
#[test]
fn reload_replaces_table_module_that_turned_non_table() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let (lua, vfs) = boot_two_file_project(root, ENEMY_V1);
    fs::write(
        root.join("enemy.lua"),
        "return function(x) return x * 2 end",
    )
    .unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let kind: String = lua.load("return type(Enemy)").eval().unwrap();
    assert_eq!(kind, "function");
    let doubled: i32 = lua.load("return Enemy(21)").eval().unwrap();
    assert_eq!(doubled, 42);
}

/// Modules that never returned a table keep reloading exactly as they did
/// before identity keeping existed (story: non-table modules unaffected).
#[test]
fn reload_non_table_module_keeps_today_behavior() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "slogan = require('slogan')").unwrap();
    fs::write(root.join("slogan.lua"), "return 'v1'").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    fs::write(root.join("slogan.lua"), "return 'v2'").unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let slogan: String = lua.globals().get("slogan").unwrap();
    assert_eq!(slogan, "v2");
}

/// A module a reload never re-required keeps its stash entry, so a lazy
/// `require` at a later point still merges into the old identity instead of
/// breaking objects that held it.
#[test]
fn lazy_require_after_reload_keeps_identity() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(root.join("lazy.lua"), "return { VERSION = 1 }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.load("_old = require('lazy')").exec().unwrap();
    fs::write(root.join("lazy.lua"), "return { VERSION = 2 }").unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    // The reload's re-run never required `lazy`; require it now.
    let ok: bool = lua
        .load("local m = require('lazy'); return m == _old and m.VERSION == 2")
        .eval()
        .unwrap();
    assert!(ok, "lazy require must merge into the old identity");
}

/// Modules injected through `package.preload` are neither dropped nor
/// stashed, even when a same-named file exists in the VFS: they are not
/// file-backed, and dropping them would re-run the preload function on
/// every save.
#[test]
fn clear_user_modules_leaves_preload_backed_modules_alone() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    // Both a preload injection and a same-named file on disk.
    fs::write(root.join("injected.lua"), "return { from = 'file' }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    lua.load(
        r#"
package.preload["injected"] = function() return { from = "preload" } end
inj = require("injected")
"#,
    )
    .exec()
    .unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    let ok: bool = lua
        .load(
            r#"local v = package.loaded["injected"]
               return v ~= nil and v == inj and v.from == "preload""#,
        )
        .eval()
        .unwrap();
    assert!(ok, "preload-backed module must survive the clear untouched");
}

/// The merge must bypass metamethods: a module guarded by a read-only
/// `__newindex` merges without raising, and the guard is replaced by the
/// new chunk's metatable (or none).
#[test]
fn reload_merge_bypasses_metatable_guards() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "M = require('guard')").unwrap();
    fs::write(
        root.join("guard.lua"),
        r#"
local M = {}
return setmetatable(M, {
  __newindex = function() error("module is read-only", 0) end,
  __index = { VERSION = "v1" },
})
"#,
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let m: LuaTable = lua.globals().get("M").unwrap();
    lua.globals().set("_old_m", m).unwrap();
    fs::write(root.join("guard.lua"), "return { VERSION = 'v2' }").unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let ok: bool = lua
        .load(
            r#"return M == _old_m and M.VERSION == 'v2'
               and getmetatable(M) == nil"#,
        )
        .eval()
        .unwrap();
    assert!(
        ok,
        "merge must rawset past __newindex and adopt the new (nil) metatable"
    );
}

/// The regression behind "fields populated after boot came back nil forever":
/// a module whose own functions write runtime fields (`M.refresh()`-style)
/// used to close over the orphaned fresh table, so the merge left the old
/// identity without the fields and the re-run code wrote a table nobody
/// read. The wrapper must rewire those closures onto the old identity, so a
/// consumer that receives the module table as a parameter (the way a system
/// prologue passes its state snapshot to handlers) sees refreshed values.
#[test]
fn reload_rewires_runtime_module_fields_to_the_old_identity() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        r#"
local S = require("state")
State = State or {}
State.source = S
State.handler = function(s) State.observed = s.shot_damage end
function _update(dt)
  S.refresh()
  State.handler(S)
end
"#,
    )
    .unwrap();
    fs::write(
        root.join("state.lua"),
        r#"
local M = {}

function M.refresh()
  M.shot_damage = 5
end

return M
"#,
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_update")
        .unwrap()
        .call::<()>(0.016)
        .unwrap();
    let observed: i64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("observed")
        .unwrap();
    assert_eq!(observed, 5, "boot must populate the snapshot normally");

    // A save of ANY file reloads the graph; the snapshot fields were never
    // top-level declarations, so only the rewiring keeps them reachable
    // through the old identity the handler is still passed.
    fs::write(root.join("extra.lua"), "-- touched\n").unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_update")
        .unwrap()
        .call::<()>(0.016)
        .unwrap();

    let ok: bool = lua
        .load(
            r#"return State.observed == 5
               and State.source == require('state')
               and require('state').shot_damage == 5"#,
        )
        .eval()
        .unwrap();
    assert!(
        ok,
        "refresh must write the merged identity, not the orphaned fresh table"
    );
}

/// Chunk-local helpers (functions not exposed on the module table) write
/// module fields too — `build_groups()` assigning `World.TICK` is the
/// canonical case. They are reachable only through the upvalue graph of the
/// exposed functions, and the rewire must find them there.
#[test]
fn reload_rewires_chunk_local_helpers_through_upvalues() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        r#"
local World = require("world")
State = State or {}
State.world = World
World.build()
function _update(dt)
  State.tick = World.TICK
end
"#,
    )
    .unwrap();
    fs::write(
        root.join("world.lua"),
        r#"
local World = {}

local function build_groups()
  World.TICK = 41
end

function World.build()
  State.world_built = true
  build_groups()
end

return World
"#,
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_update")
        .unwrap()
        .call::<()>(0.016)
        .unwrap();
    let tick: i64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("tick")
        .unwrap();
    assert_eq!(tick, 41, "boot must assign the group id normally");

    fs::write(root.join("extra.lua"), "-- touched\n").unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_update")
        .unwrap()
        .call::<()>(0.016)
        .unwrap();

    let ok: bool = lua
        .load(
            r#"return State.tick == 41
               and State.world == require('world')
               and require('world').TICK == 41"#,
        )
        .eval()
        .unwrap();
    assert!(
        ok,
        "the chunk-local helper's write must land on the old identity"
    );
}

/// The compile gate: every listed path must compile, deleted files and meta
/// stubs are skipped, and the first failure reports the file.
#[test]
fn compile_scripts_passes_clean_and_flags_broken_paths() {
    let lua = crate::core::lua::new_lua();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(root.join("good.lua"), "return 1").unwrap();
    fs::write(root.join("broken.lua"), "local x = }").unwrap();
    // ---@meta stubs never execute; they must never block a reload.
    fs::write(root.join("stubs.lua"), "---@meta\nreturn 1").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));

    // Clean set: OK. Deleted file: skipped (cannot compile what is gone).
    assert!(compile_scripts(&lua, vfs.as_ref(), &["good.lua".into(), "gone.lua".into()]).is_ok());
    assert!(compile_scripts(&lua, vfs.as_ref(), &["stubs.lua".into()]).is_ok());

    // Broken file: Err naming the file and the compile failure.
    let err = compile_scripts(
        &lua,
        vfs.as_ref(),
        &["good.lua".into(), "broken.lua".into()],
    )
    .expect_err("a syntax error must fail the compile gate");
    assert!(err.contains("broken.lua"), "got: {err}");
}

/// Copies the checked-in `examples/live_reload_demo` Lua files into a temp
/// project (the in-repo originals must stay pristine), so the reload-cycle
/// tests below exercise the exact demo the manual points at. Requires
/// `cargo test` from the repo root, same as `every_example_script_parses`.
fn copy_live_reload_demo(root: &std::path::Path) {
    let demo = std::path::Path::new("examples/systems/live_reload_demo");
    assert!(
        demo.is_dir(),
        "examples/systems/live_reload_demo missing; test must run from repo root"
    );
    for name in ["main.lua", "enemy.lua", "slogan.lua", "live.lua"] {
        fs::copy(demo.join(name), root.join(name)).unwrap_or_else(|e| panic!("copy {name}: {e}"));
    }
}

/// Boots the copied demo project with a stub `usagi` table (the real engine
/// registers the API surface around `require`; the demo's top-level
/// `usagi.menu_item` call only needs to exist) and runs `_init`.
fn boot_live_reload_demo(root: &std::path::Path) -> (Lua, Rc<dyn VirtualFs>) {
    let lua = crate::core::lua::new_lua();
    lua.load("usagi = { menu_item = function() end, GAME_W = 480, GAME_H = 270 }")
        .exec()
        .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    lua.globals()
        .get::<LuaFunction>("_init")
        .unwrap()
        .call::<()>(())
        .unwrap();
    (lua, vfs)
}

/// The demo end to end: boot, "save" edits to enemy.lua and slogan.lua, run
/// the reload seam, and check the full mechanic matrix from the demo's
/// README — identity kept, edits merged, removals removed, `State` and
/// `_init` untouched, non-table module replaced.
#[test]
fn live_reload_demo_applies_edits_to_running_state() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    copy_live_reload_demo(root);
    let (lua, vfs) = boot_live_reload_demo(root);
    // The demo's main.lua keeps its module handles as file-scope locals (the
    // manual's rule); the harness reads the cached module table instead.
    let old_enemy: LuaTable = lua.load("return package.loaded['enemy']").eval().unwrap();
    lua.globals().set("_old_enemy", old_enemy).unwrap();
    // A few live frames so live.lua's runtime counter is populated pre-reload.
    for _ in 0..3 {
        lua.globals()
            .get::<LuaFunction>("_update")
            .unwrap()
            .call::<()>(0.016)
            .unwrap();
    }

    // The developer edits both files and saves.
    let enemy = fs::read_to_string(root.join("enemy.lua")).unwrap();
    let edited = enemy
        .replace("Enemy.VERSION = \"v1\"", "Enemy.VERSION = \"v2\"")
        .replace("Enemy.LEGACY = \"delete me and save\"\n", "")
        .replace(
            "Enemy.TUNING = { speed = 14, legacy = 7 }",
            "Enemy.TUNING = { speed = 40 }",
        )
        .replace(
            "Enemy.TUNING = {",
            "Enemy.EXTRA = \"just added\"\nEnemy.TUNING = {",
        );
    assert_ne!(
        enemy, edited,
        "the demo file must contain the edited literals"
    );
    fs::write(root.join("enemy.lua"), edited).unwrap();
    fs::write(root.join("slogan.lua"), "return \"fresh slogan\"").unwrap();
    // live.lua: bump the declared constant the runtime snapshot re-derives
    // from. After the reload this must show up through the old identity.
    let live = fs::read_to_string(root.join("live.lua")).unwrap();
    fs::write(
        root.join("live.lua"),
        live.replace("M.DAMAGE = 5", "M.DAMAGE = 9"),
    )
    .unwrap();

    // The dev session's script-reload seam: compile gate, clear, re-run.
    compile_scripts(
        &lua,
        vfs.as_ref(),
        &["enemy.lua".into(), "slogan.lua".into(), "live.lua".into()],
    )
    .unwrap_or_else(|e| panic!("edited demo must compile: {e}"));
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();

    let check = |snippet: &str| -> bool {
        lua.load(snippet)
            .eval::<bool>()
            .unwrap_or_else(|e| panic!("{snippet}: {e}"))
    };
    assert!(
        check("return State.reloads == 2"),
        "top level re-ran exactly once more"
    );
    assert!(
        check("return State.spawned_at == 0"),
        "_init did not run again"
    );
    assert!(
        check("return _old_enemy == require('enemy')"),
        "the class module keeps its identity across the reload"
    );
    assert!(
        check("return require('enemy').VERSION == 'v2'"),
        "edited constant applied"
    );
    assert!(
        check("return require('enemy').LEGACY == nil"),
        "removed constant is really gone"
    );
    assert!(
        check(
            "return require('enemy').TUNING.speed == 40 and require('enemy').TUNING.legacy == nil"
        ),
        "nested table replaced, not merged"
    );
    assert!(
        check("return require('enemy').EXTRA == 'just added'"),
        "added field present"
    );
    assert!(
        check("return State.enemies[1]:describe() == 'hp=3 @v2'"),
        "a pre-save enemy calls the edited method"
    );
    // The demo keeps `slogan` as a file-scope local; read it via require.
    let slogan: String = lua.load("return require('slogan')").eval().unwrap();
    assert_eq!(slogan, "fresh slogan", "non-table module replaced");

    // One live frame after the reload: live.lua's refresh re-derives its
    // runtime fields through the rewired identity. Pre-rewiring this exact
    // read stuck nil forever (the [resolve] ... nil regression).
    lua.globals()
        .get::<LuaFunction>("_update")
        .unwrap()
        .call::<()>(0.016)
        .unwrap();
    assert!(
        check(
            "return State.live_damage == 9
               and State.live_ticks == 1
               and require('live').damage == 9
               and require('live').DAMAGE == 9"
        ),
        "runtime module fields re-derive through the rewired identity"
    );
}

/// The demo's compile-skip story: a half-typed save is skipped by the gate —
/// nothing is cleared, the previous code keeps running — and after the fix,
/// everything saved since (including other files edited while it was broken)
/// applies together.
#[test]
fn live_reload_demo_skips_broken_save_then_applies_the_backlog() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    copy_live_reload_demo(root);
    let (lua, vfs) = boot_live_reload_demo(root);
    let old_enemy: LuaTable = lua.load("return package.loaded['enemy']").eval().unwrap();
    lua.globals().set("_old_enemy", old_enemy).unwrap();
    let old_slogan: String = lua.load("return require('slogan')").eval().unwrap();

    // Save 1: a syntax error in enemy.lua (the "half-typed save").
    fs::write(root.join("enemy.lua"), "local Enemy = }").unwrap();
    let gate = compile_scripts(&lua, vfs.as_ref(), &["enemy.lua".into()]);
    assert!(gate.is_err(), "the broken save must fail the compile gate");

    // The seam does nothing on a gate failure: cached modules and globals
    // are untouched, main did not re-run.
    assert!(
        lua.load("return _old_enemy == require('enemy')")
            .eval::<bool>()
            .unwrap(),
        "the old module table must still be the live one"
    );
    let state: LuaTable = lua.globals().get("State").unwrap();
    let reloads: i32 = state.get("reloads").unwrap();
    assert_eq!(reloads, 1, "main must not re-run on a skipped reload");

    // Save 2 (while the game still runs the old code): fix enemy.lua AND
    // edit slogan.lua.
    fs::copy(
        std::path::Path::new("examples/systems/live_reload_demo/enemy.lua"),
        root.join("enemy.lua"),
    )
    .unwrap();
    let enemy = fs::read_to_string(root.join("enemy.lua")).unwrap();
    fs::write(
        root.join("enemy.lua"),
        enemy.replace("Enemy.VERSION = \"v1\"", "Enemy.VERSION = \"v2-fixed\""),
    )
    .unwrap();
    fs::write(root.join("slogan.lua"), "return \"backlogged\"").unwrap();

    // The next good save applies the backlog in one reload.
    compile_scripts(
        &lua,
        vfs.as_ref(),
        &["enemy.lua".into(), "slogan.lua".into()],
    )
    .unwrap_or_else(|e| panic!("fixed files must compile: {e}"));
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();

    let check = |snippet: &str| -> bool {
        lua.load(snippet)
            .eval::<bool>()
            .unwrap_or_else(|e| panic!("{snippet}: {e}"))
    };
    assert!(
        check("return State.reloads == 2"),
        "exactly one reload applied the backlog"
    );
    assert!(
        check("return require('enemy').VERSION == 'v2-fixed'"),
        "the fix applied"
    );
    assert!(
        check("return _old_enemy == require('enemy')"),
        "identity is kept even after the skip + fix cycle"
    );
    let slogan: String = lua.load("return require('slogan')").eval().unwrap();
    assert_ne!(
        slogan, old_slogan,
        "the file edited while broken applied too"
    );
    assert_eq!(slogan, "backlogged");
}
