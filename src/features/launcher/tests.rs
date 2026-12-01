//! features/launcher/tests.rs (v2.0)
//!
//! Drop-target resolution only; the window loop needs a display. 4 tests.

use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn folder_with_main_lua_resolves_to_that_folder() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), b"-- main").unwrap();
    let resolved = resolve_project(dir.path()).unwrap();
    assert_eq!(resolved, fs::canonicalize(dir.path()).unwrap());
}

#[test]
fn folder_without_main_lua_is_rejected() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("other.lua"), b"-- not main").unwrap();
    assert!(resolve_project(dir.path()).is_err());
}

#[test]
fn lua_file_resolves_to_the_file() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("game.lua");
    fs::write(&file, b"-- game").unwrap();
    let resolved = resolve_project(&file).unwrap();
    assert_eq!(resolved, fs::canonicalize(&file).unwrap());
}

#[test]
fn non_lua_file_is_rejected() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, b"nope").unwrap();
    assert!(resolve_project(&file).is_err());
}
