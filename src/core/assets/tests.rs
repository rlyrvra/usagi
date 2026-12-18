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

