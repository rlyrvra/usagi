//! core/api/data/tests.rs (v2.0)
//!
//! Top-level `usagi.read_json` must resolve when the chunk runs, so every
//! headless caller registers the data API before `load_script`. Pre-1.0
//! regressions in either path break tools silently. 1 test, moved verbatim
//! from core/api/tests.rs.

use super::*;
use crate::core::api::setup_api;
use crate::core::assets::load_script;
use crate::core::vfs::FsBacked;
use std::fs;

#[test]
fn register_data_api_supports_top_level_read_json() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("data")).unwrap();
    fs::write(root.join("data").join("test.json"), r#"{"word":"bird"}"#).unwrap();
    let script = root.join("main.lua");
    fs::write(
        &script,
        "data = usagi.read_json(\"test.json\")\nfunction _config() return { game_id = \"t.t.t\" } end\n",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
    register_data_api(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let data: LuaTable = lua.globals().get("data").unwrap();
    assert_eq!(data.get::<String>("word").unwrap(), "bird");
}
