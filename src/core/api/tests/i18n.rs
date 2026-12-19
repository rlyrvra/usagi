//! core/api/tests/i18n.rs (v1.0)
//!
//! Headless coverage for the `i18n` subsystem. `usagi.read_json` is faked
//! with an in-VM registry (same trick as preload.rs): the locked
//! semantics under test are the fallback chain, dot paths, interpolation,
//! and the missing-key rendering.

use crate::core::api::setup_api;
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        Files = {
          ["strings/en.json"] = {
            menu = { start = "Start", options = "Options" },
            scene = { title = "Skyvault", thanks = "Thanks, {{name}}!" },
            hud = { score = "Score: {{points}}" },
          },
          ["strings/es.json"] = {
            menu = { start = "Jugar" },
          },
        }
        usagi.read_json = function(path)
          if not Files[path] then
            error("usagi.read_json: data/" .. path .. " not found", 0)
          end
          return Files[path]
        end
        "#,
    )
    .exec()
    .unwrap();
    lua
}

fn boot_loaded() -> Lua {
    let lua = boot();
    lua.load(
        r#"
        -- Load order = fallback chain: en first, es falls back to en.
        i18n.load({ en = "strings/en.json" })
        i18n.load({ es = "strings/es.json" })
        i18n.locale("es")
        "#,
    )
    .exec()
    .unwrap();
    lua
}

#[test]
fn fallback_chain_walks_load_order() {
    let lua = boot_loaded();
    // es has menu.start; en has the rest.
    assert_eq!(
        lua.load("return i18n.t('menu.start')")
            .eval::<String>()
            .unwrap(),
        "Jugar"
    );
    assert_eq!(
        lua.load("return i18n.t('menu.options')")
            .eval::<String>()
            .unwrap(),
        "Options",
        "missing in es, falls back to en"
    );
    assert_eq!(
        lua.load("return i18n.t('scene.title')")
            .eval::<String>()
            .unwrap(),
        "Skyvault"
    );
}

#[test]
fn dot_paths_and_interpolation() {
    let lua = boot_loaded();
    lua.load("i18n.locale('en')").exec().unwrap();
    assert_eq!(
        lua.load("return i18n.t('scene.thanks', { name = 'Ana' })")
            .eval::<String>()
            .unwrap(),
        "Thanks, Ana!"
    );
    assert_eq!(
        lua.load("return i18n.t('hud.score', { points = 120 })")
            .eval::<String>()
            .unwrap(),
        "Score: 120"
    );
    // Missing var stays visible, never a blank or an error.
    assert_eq!(
        lua.load("return i18n.t('hud.score')")
            .eval::<String>()
            .unwrap(),
        "Score: {{points}}"
    );
    // Non-string values render via tostring, error-free (a table renders
    // with its address; just assert the prefix landed).
    let rendered = lua
        .load("return i18n.t('hud.score', { points = { 1, 2 } })")
        .eval::<String>()
        .unwrap();
    assert!(
        rendered.starts_with("Score: table:"),
        "table values render without error, got: {rendered}"
    );
}

#[test]
fn missing_keys_render_greppable() {
    let lua = boot_loaded();
    assert_eq!(
        lua.load("return i18n.t('scene.does_not_exist')")
            .eval::<String>()
            .unwrap(),
        "[scene.does_not_exist]"
    );
    assert_eq!(
        lua.load("return i18n.t('no.such.key.at.all')")
            .eval::<String>()
            .unwrap(),
        "[no.such.key.at.all]"
    );
}

#[test]
fn locale_switch_errors_name_the_loaded_set() {
    let lua = boot_loaded();
    assert_eq!(
        lua.load("return i18n.locale()").eval::<String>().unwrap(),
        "es"
    );
    lua.load("i18n.locale('en')").exec().unwrap();
    assert_eq!(
        lua.load("return i18n.locale()").eval::<String>().unwrap(),
        "en"
    );
    let err = lua
        .load("i18n.locale('de')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown locale 'de'"), "got: {err}");
    assert!(err.contains("en, es"), "got: {err}");
}

#[test]
fn reload_replaces_tables() {
    let lua = boot();
    lua.load(
        r#"
        i18n.load({ en = "strings/en.json" })
        i18n.locale("en")
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        lua.load("return i18n.t('menu.start')")
            .eval::<String>()
            .unwrap(),
        "Start"
    );
    // "Edit the file": swap the fake content, re-run the load (what a
    // reload does to the top-level chunk).
    lua.load(
        r#"
        Files["strings/en.json"] = {
          menu = { start = "Begin" },
        }
        i18n.load({ en = "strings/en.json" })
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        lua.load("return i18n.t('menu.start')")
            .eval::<String>()
            .unwrap(),
        "Begin",
        "edited strings refresh on the reload re-run"
    );
    // Locale choice sticks across a load.
    assert_eq!(
        lua.load("return i18n.locale()").eval::<String>().unwrap(),
        "en"
    );
}

#[test]
fn bad_source_errors_at_load_time() {
    let lua = boot();
    let err = lua
        .load("i18n.load({ de = 'strings/missing.json' })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("reading locale 'de'"), "got: {err}");
}
