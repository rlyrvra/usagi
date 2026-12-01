//! cli/tests.rs (v1.0)
//!
//! All three accepted argument shapes, both rejection paths, and the
//! directory-wins precedence rule. 6 tests.

use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn resolves_direct_lua_file() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("game.lua");
    fs::write(&file, "-- test").unwrap();
    let arg = file.to_str().unwrap();
    assert_eq!(resolve_script_path(arg).unwrap(), arg);
}

#[test]
fn resolves_dir_with_main_lua() {
    let dir = TempDir::new().unwrap();
    let main = dir.path().join("main.lua");
    fs::write(&main, "-- test").unwrap();
    let resolved = resolve_script_path(dir.path().to_str().unwrap()).unwrap();
    assert_eq!(resolved, main.to_str().unwrap());
}

#[test]
fn errors_for_dir_without_main_lua() {
    let dir = TempDir::new().unwrap();
    let err = resolve_script_path(dir.path().to_str().unwrap()).unwrap_err();
    assert!(err.contains("no main.lua"), "got: {err}");
}

#[test]
fn errors_for_missing_path() {
    let err = resolve_script_path("/definitely/not/a/real/path/xyzzy").unwrap_err();
    assert!(err.contains("not found"), "got: {err}");
}

#[test]
fn adds_lua_extension_when_missing() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("foo.lua");
    fs::write(&file, "-- test").unwrap();
    let bare = dir.path().join("foo");
    let resolved = resolve_script_path(bare.to_str().unwrap()).unwrap();
    assert_eq!(resolved, file.to_str().unwrap());
}

#[test]
fn dir_takes_precedence_over_sibling_lua() {
    let dir = TempDir::new().unwrap();
    let subdir = dir.path().join("foo");
    fs::create_dir(&subdir).unwrap();
    let main = subdir.join("main.lua");
    fs::write(&main, "-- dir").unwrap();
    let sibling = dir.path().join("foo.lua");
    fs::write(&sibling, "-- sibling").unwrap();
    let resolved = resolve_script_path(subdir.to_str().unwrap()).unwrap();
    assert_eq!(resolved, main.to_str().unwrap());
}
