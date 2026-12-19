//! core/api/tests/preload.rs (v1.0)
//!
//! Headless coverage for the `preload` loader. `usagi.read_json` /
//! `read_text` are faked (registry tables in the VM) so no VFS plumbing
//! is needed: the loader's own semantics (budget, error capture,
//! progress math, done state) are what the tests lock.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    // Fake the data readers: 3 files exist, "missing.json" and
    // "broken.json" fail.
    lua.load(
        r#"
        Files = {
          ["levels.json"] = { levels = { { name = "atrium" } } },
          ["intro.txt"] = "hello line",
          ["strings/en.json"] = { start = "Start" },
        }
        usagi.read_json = function(path)
          if not Files[path] then
            error("usagi.read_json: data/" .. path .. " not found", 0)
          end
          return Files[path]
        end
        usagi.read_text = function(path)
          if not Files[path] then
            error("usagi.read_text: data/" .. path .. " not found", 0)
          end
          return Files[path]
        end
        "#,
    )
    .exec()
    .unwrap();
    lua
}

#[test]
fn one_path_per_step_and_progress_math() {
    let lua = boot();
    lua.load(
        r#"
        State = { loader = preload.new({ "levels.json", "intro.txt",
                                         "strings/en.json" }) }
        State.steps = {}
        "#,
    )
    .exec()
    .unwrap();
    for _ in 0..4 {
        lua.load(
            r#"
            State.steps[#State.steps + 1] = preload.step(State.loader)
            State.progress = State.progress or {}
            State.progress[#State.progress + 1] = preload.progress(State.loader)
            "#,
        )
        .exec()
        .unwrap();
    }
    let steps: Vec<String> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("steps")
        .unwrap();
    assert_eq!(steps, vec!["loading", "loading", "done", "done"]);
    let progress: Vec<f64> = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("progress")
        .unwrap();
    assert!(
        (progress[0] - 1.0 / 3.0).abs() < 1e-9,
        "progress[0] = {progress:?}"
    );
    assert!((progress[1] - 2.0 / 3.0).abs() < 1e-9);
    assert!((progress[2] - 1.0).abs() < 1e-9);
    assert!((progress[3] - 1.0).abs() < 1e-9, "step after done stays 1");
}

#[test]
fn budget_loads_multiple_paths_per_step() {
    let lua = boot();
    lua.load(
        r#"
        State = { loader = preload.new({ "levels.json", "intro.txt",
                                         "strings/en.json" }) }
        State.first = preload.step(State.loader, 2)
        State.after_two = preload.progress(State.loader)
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        lua.globals()
            .get::<LuaTable>("State")
            .unwrap()
            .get::<String>("first")
            .unwrap(),
        "loading"
    );
    let p: f64 = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get("after_two")
        .unwrap();
    assert!((p - 2.0 / 3.0).abs() < 1e-9);
}

#[test]
fn read_errors_are_captured_not_thrown() {
    let lua = boot();
    lua.load(
        r#"
        State = { loader = preload.new({ "levels.json", "missing.json",
                                         "broken.json" }) }
        while preload.step(State.loader) == "loading" do end
        "#,
    )
    .exec()
    .unwrap();
    let state = lua.globals().get::<LuaTable>("State").unwrap();
    let loader = state.get::<LuaTable>("loader").unwrap();
    let results = loader.get::<LuaTable>("results").unwrap();
    assert!(
        results.get::<LuaTable>("levels.json").is_ok(),
        "the good file landed in results"
    );
    let errors = loader.get::<LuaTable>("errors").unwrap();
    let missing: String = errors.get("missing.json").unwrap();
    assert!(missing.contains("not found"), "got: {missing}");
    let broken: String = errors.get("broken.json").unwrap();
    assert!(broken.contains("not found"), "got: {broken}");
    let error_count: u32 = lua
        .load("local n = 0; for _ in pairs(State.loader.errors) do n = n + 1 end; return n")
        .eval()
        .unwrap();
    assert_eq!(error_count, 2, "both failures captured");
    let done: String = loader.get("state").unwrap();
    assert_eq!(done, "done", "errors count as resolved");
}

#[test]
fn json_vs_text_by_extension() {
    let lua = boot();
    lua.load(
        r#"
        State = { loader = preload.new({ "levels.json", "intro.txt" }) }
        preload.step(State.loader, 10)
        "#,
    )
    .exec()
    .unwrap();
    let results: LuaTable = lua
        .globals()
        .get::<LuaTable>("State")
        .unwrap()
        .get::<LuaTable>("loader")
        .unwrap()
        .get("results")
        .unwrap();
    let levels: LuaTable = results.get("levels.json").unwrap();
    assert!(
        levels.get::<LuaTable>("levels").is_ok(),
        "json files decode to tables"
    );
    let intro: String = results.get("intro.txt").unwrap();
    assert_eq!(intro, "hello line", "text files decode to strings");
}

#[test]
fn shape_errors_name_the_call_site() {
    let lua = boot();
    let err = lua
        .load("preload.new({ 1, 2 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("paths[1] must be a string"), "got: {err}");
    let err = lua.load("preload.step({})").exec().unwrap_err().to_string();
    assert!(err.contains("must be a loader"), "got: {err}");
    let err = lua
        .load("preload.step(preload.new({ 'levels.json' }), 0)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("budget must be a number >= 1"), "got: {err}");
}
