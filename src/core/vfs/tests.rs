//! core/vfs/bundle/tests.rs (v2.1)
//!
//! Both backends: script/asset reads, module resolution and its rejection
//! paths, meta-chunk exclusion, case-mismatch detection, the mtime watchers,
//! and the name-hint / bundle-exposure defaults. 29 tests, moved verbatim from
//! the inline module.
//!
//! `from_script_path_bare_filename_uses_dot_as_root` reads the private
//! `FsBacked::root` field, and several tests call private free functions; both
//! reach them through the glob import below, so no visibility changes are
//! needed.
use super::safe_path::module_candidates;
use super::walk::on_disk_case;
use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[test]
fn fs_backed_reads_script_and_supports_reload() {
    let dir = TempDir::new().unwrap();
    let script = dir.path().join("game.lua");
    fs::write(&script, b"-- hello").unwrap();
    let vfs = FsBacked::from_script_path(&script);
    assert_eq!(vfs.read_script().as_deref(), Some(b"-- hello".as_slice()));
    assert!(vfs.supports_reload());
}

/// `usagi dev main.lua` (bare filename, no directory component) used
/// to silently break live reload because `Path::parent` returns
/// `Some("")` for bare names — not `None` — so the empty-path root
/// failed every `read_dir` and `freshest_lua_mtime` returned `None`.
/// Treat empty parents as "." so the watcher walks the CWD.
#[test]
fn from_script_path_bare_filename_uses_dot_as_root() {
    let vfs = FsBacked::from_script_path(Path::new("main.lua"));
    assert_eq!(vfs.root, PathBuf::from("."));
}

#[test]
fn fs_backed_missing_sprites_returns_none() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("g.lua"), b"").unwrap();
    let vfs = FsBacked::from_script_path(&dir.path().join("g.lua"));
    assert!(vfs.read_sprites().is_none());
    assert!(vfs.sprites_mtime().is_none());
}

#[test]
fn fs_backed_lists_sfx_stems() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir(root.join("sfx")).unwrap();
    fs::write(root.join("sfx/jump.wav"), b"wav").unwrap();
    fs::write(root.join("sfx/coin.wav"), b"wav").unwrap();
    fs::write(root.join("sfx/readme.txt"), b"nope").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    let mut stems = vfs.sfx_stems();
    stems.sort();
    assert_eq!(stems, vec!["coin".to_string(), "jump".to_string()]);
    assert_eq!(vfs.read_sfx("jump").as_deref(), Some(b"wav".as_slice()));
    assert!(vfs.read_sfx("missing").is_none());
}

#[test]
fn module_candidates_normalizes_dots() {
    assert_eq!(
        module_candidates("foo"),
        Some(vec!["foo.lua".into(), "foo/init.lua".into()])
    );
    assert_eq!(
        module_candidates("a.b.c"),
        Some(vec!["a/b/c.lua".into(), "a/b/c/init.lua".into()])
    );
}

#[test]
fn module_candidates_rejects_unsafe_names() {
    assert_eq!(module_candidates(""), None);
    assert_eq!(module_candidates("../escape"), None);
    assert_eq!(module_candidates("foo/bar"), None);
    assert_eq!(module_candidates("foo\\bar"), None);
    assert_eq!(module_candidates(".foo"), None);
    assert_eq!(module_candidates("foo."), None);
    assert_eq!(module_candidates("foo..bar"), None);
}

#[test]
fn on_disk_case_finds_mismatch() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("Foobar.lua"), b"-- foobar").unwrap();
    assert_eq!(
        on_disk_case(root, "foobar.lua"),
        Some("Foobar.lua".to_string())
    );
}

#[test]
fn on_disk_case_none_when_exact_match() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("Foobar.lua"), b"-- foobar").unwrap();
    assert_eq!(on_disk_case(root, "Foobar.lua"), None);
}

#[test]
fn on_disk_case_checks_every_segment() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("World")).unwrap();
    fs::write(root.join("World/Tiles.lua"), b"-- tiles").unwrap();
    assert_eq!(
        on_disk_case(root, "world/tiles.lua"),
        Some("World/Tiles.lua".to_string())
    );
}

#[test]
fn is_meta_chunk_recognizes_lsp_marker() {
    assert!(is_meta_chunk(b"---@meta\ngfx = {}\n"));
    // Marker on the second line after a blank line still counts —
    // the first non-empty line is what matters.
    assert!(is_meta_chunk(b"\n---@meta\nstuff\n"));
    // Indented marker is fine: trim_start handles it.
    assert!(is_meta_chunk(b"  ---@meta\n"));
    // Plain comment is not a meta marker.
    assert!(!is_meta_chunk(b"-- normal comment\nlocal x = 1\n"));
    // Real code without a marker is not meta.
    assert!(!is_meta_chunk(b"local M = {}\nreturn M\n"));
    assert!(!is_meta_chunk(b""));
}

#[test]
fn fs_backed_read_module_skips_meta_files() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("meta")).unwrap();
    fs::write(root.join("meta/usagi.lua"), b"---@meta\ngfx = {}\n").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    assert!(
        vfs.read_module("meta.usagi").is_none(),
        "meta-marked files must not be loadable via require"
    );
}

#[test]
fn fs_backed_read_module_resolves_dots_and_init() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::write(root.join("enemies.lua"), b"-- enemies").unwrap();
    fs::create_dir_all(root.join("world")).unwrap();
    fs::write(root.join("world/tiles.lua"), b"-- tiles").unwrap();
    fs::create_dir_all(root.join("ui")).unwrap();
    fs::write(root.join("ui/init.lua"), b"-- ui init").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    assert_eq!(
        vfs.read_module("enemies").map(|(b, _)| b),
        Some(b"-- enemies".to_vec())
    );
    assert_eq!(
        vfs.read_module("world.tiles").map(|(b, _)| b),
        Some(b"-- tiles".to_vec())
    );
    assert_eq!(
        vfs.read_module("ui").map(|(b, _)| b),
        Some(b"-- ui init".to_vec())
    );
    assert!(vfs.read_module("missing").is_none());
    // Unsafe names are rejected even if a matching file would exist.
    assert!(vfs.read_module("..").is_none());
}

#[test]
fn bundle_backed_read_module_resolves_dots_and_init() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"".to_vec());
    b.insert("enemies.lua", b"-- enemies".to_vec());
    b.insert("world/tiles.lua", b"-- tiles".to_vec());
    b.insert("ui/init.lua", b"-- ui init".to_vec());
    let vfs = BundleBacked::new(b);
    assert_eq!(
        vfs.read_module("enemies").map(|(b, _)| b),
        Some(b"-- enemies".to_vec())
    );
    assert_eq!(
        vfs.read_module("world.tiles").map(|(b, _)| b),
        Some(b"-- tiles".to_vec())
    );
    assert_eq!(
        vfs.read_module("ui").map(|(b, _)| b),
        Some(b"-- ui init".to_vec())
    );
    assert!(vfs.read_module("missing").is_none());
}

#[test]
fn bundle_backed_reads_mapped_paths() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- bundled".to_vec());
    b.insert("sprites.png", vec![1, 2, 3]);
    b.insert("sfx/jump.wav", vec![4, 5, 6]);
    let vfs = BundleBacked::new(b);
    assert_eq!(vfs.read_script().as_deref(), Some(b"-- bundled".as_slice()));
    assert_eq!(vfs.read_sprites().as_deref(), Some([1, 2, 3].as_slice()));
    assert_eq!(vfs.read_sfx("jump").as_deref(), Some([4, 5, 6].as_slice()));
    assert_eq!(vfs.sfx_stems(), vec!["jump".to_string()]);
    assert!(!vfs.supports_reload());
}

#[test]
fn freshest_lua_mtime_tracks_files_outside_package_loaded() {
    // Regression for the live-reload "stuck after a partial-reload
    // failure" bug: the watcher must see a save to any .lua file in
    // the project, even one that's not currently in `package.loaded`.
    // Walking `package.loaded` alone (the old approach) hid orphans
    // and made saves silently no-op until restart.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("nested/orphan.lua"), b"return {}").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    let baseline = vfs
        .freshest_lua_mtime()
        .expect("baseline mtime present with files on disk");
    // Bump the orphan's mtime. `set_modified` needs a write-capable
    // handle on Windows; OpenOptions::write gets the right access bits
    // portably.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::OpenOptions::new()
        .write(true)
        .open(root.join("nested/orphan.lua"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    let after = vfs
        .freshest_lua_mtime()
        .expect("still have an mtime after bump");
    assert!(
        after > baseline,
        "saving any project .lua file must move freshest forward (baseline={baseline:?}, after={after:?})"
    );
}

#[test]
fn freshest_lua_mtime_is_none_when_no_lua_files() {
    let dir = TempDir::new().unwrap();
    let vfs = FsBacked::from_project_dir(dir.path().to_path_buf());
    assert!(vfs.freshest_lua_mtime().is_none());
}

#[test]
fn freshest_lua_mtime_ignores_meta_usagi_stub() {
    // `usagi init` ships `meta/usagi.lua` as an LSP type stub. It's
    // never executed at runtime, so saving it shouldn't trigger a
    // (wasted) live reload. Other files in `meta/` still drive
    // reload — the skip is name-specific, not directory-wide.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("meta")).unwrap();
    fs::write(root.join("meta/usagi.lua"), b"---@meta\n").unwrap();
    let vfs = FsBacked::from_project_dir(root.to_path_buf());
    assert!(
        vfs.freshest_lua_mtime().is_none(),
        "meta/usagi.lua alone must not register on the watcher"
    );
    fs::write(root.join("meta/custom.lua"), b"---@meta\n").unwrap();
    assert!(
        vfs.freshest_lua_mtime().is_some(),
        "user-authored files in meta/ are still tracked"
    );
}

#[test]
fn freshest_lua_mtime_skips_dot_directories() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git/hook.lua"), b"-- ignored").unwrap();
    let vfs = FsBacked::from_project_dir(root.to_path_buf());
    assert!(vfs.freshest_lua_mtime().is_none());
}

#[test]
fn fs_backed_reads_data_files_via_read_file() {
    // `usagi.read_json("levels/01.json")` resolves through
    // `read_file("data/levels/01.json")`. Confirm both flat and
    // nested paths reach the right bytes.
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("data/levels")).unwrap();
    fs::write(root.join("data/config.json"), br#"{"hp":3}"#).unwrap();
    fs::write(root.join("data/levels/01.json"), br#"[1,2,3]"#).unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    assert_eq!(
        vfs.read_file("data/config.json").as_deref(),
        Some(b"{\"hp\":3}".as_slice())
    );
    assert_eq!(
        vfs.read_file("data/levels/01.json").as_deref(),
        Some(b"[1,2,3]".as_slice())
    );
    // Backslash-style paths are rejected at the vfs boundary.
    assert!(vfs.read_file("data\\config.json").is_none());
    assert!(vfs.read_file("data/../main.lua").is_none());
}

#[test]
fn freshest_data_mtime_tracks_nested_files() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("data/levels")).unwrap();
    fs::write(root.join("data/config.json"), b"{}").unwrap();
    fs::write(root.join("data/levels/01.json"), b"[]").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    let baseline = vfs
        .freshest_data_mtime()
        .expect("data/ files present, baseline mtime should exist");
    // Bump the nested level's mtime; the freshest mtime must move
    // forward, otherwise hot reload of a nested data file silently
    // no-ops.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::OpenOptions::new()
        .write(true)
        .open(root.join("data/levels/01.json"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    let after = vfs
        .freshest_data_mtime()
        .expect("still have an mtime after bump");
    assert!(
        after > baseline,
        "nested data file save must move freshest forward (baseline={baseline:?}, after={after:?})"
    );
}

#[test]
fn freshest_data_mtime_is_none_without_data_dir() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    let vfs = FsBacked::from_script_path(&root.join("main.lua"));
    assert!(vfs.freshest_data_mtime().is_none());
}

#[test]
fn bundle_backed_reads_data_files_at_data_prefix() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"".to_vec());
    b.insert("data/config.json", br#"{"x":1}"#.to_vec());
    b.insert("data/levels/01.json", br#"[1,2,3]"#.to_vec());
    let vfs = BundleBacked::new(b);
    assert_eq!(
        vfs.read_file("data/config.json").as_deref(),
        Some(b"{\"x\":1}".as_slice())
    );
    assert_eq!(
        vfs.read_file("data/levels/01.json").as_deref(),
        Some(b"[1,2,3]".as_slice())
    );
    // BundleBacked has no mtimes, so hot reload no-ops in shipped builds.
    assert!(vfs.freshest_data_mtime().is_none());
}

#[test]
fn bundle_backed_freshest_lua_mtime_is_none() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- bundled".to_vec());
    let vfs = BundleBacked::new(b);
    assert!(vfs.freshest_lua_mtime().is_none());
}

#[test]
fn fs_backed_name_hint_uses_parent_for_main_lua() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("snake");
    fs::create_dir(&project).unwrap();
    fs::write(project.join("main.lua"), b"").unwrap();
    let vfs = FsBacked::from_script_path(&project.join("main.lua"));
    assert_eq!(vfs.project_name_hint().as_deref(), Some("snake"));
}

#[test]
fn fs_backed_name_hint_uses_stem_for_flat_script() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("hello.lua"), b"").unwrap();
    let vfs = FsBacked::from_script_path(&dir.path().join("hello.lua"));
    assert_eq!(vfs.project_name_hint().as_deref(), Some("hello"));
}

#[test]
fn fs_backed_name_hint_falls_back_to_root_dir_when_no_script_filename() {
    let dir = TempDir::new().unwrap();
    let project = dir.path().join("my-project");
    fs::create_dir(&project).unwrap();
    let vfs = FsBacked::from_project_dir(project);
    assert_eq!(vfs.project_name_hint().as_deref(), Some("my-project"));
}

#[test]
fn fs_backed_does_not_expose_a_bundle() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), b"").unwrap();
    let vfs = FsBacked::from_script_path(&dir.path().join("main.lua"));
    assert!(vfs.as_bundle().is_none());
}

#[test]
fn bundle_backed_exposes_its_bundle_for_hashing() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- a".to_vec());
    let vfs = BundleBacked::new(b);
    let exposed = vfs
        .as_bundle()
        .expect("BundleBacked must expose its bundle");
    // Sanity: bundle round-trip lookup via the trait sees the same data.
    assert_eq!(
        exposed.get("main.lua").map(<[u8]>::to_vec),
        Some(b"-- a".to_vec())
    );
}

#[test]
fn bundle_backed_has_no_name_hint() {
    // In-memory bundles don't carry the original project name; the
    // resolver falls through to the bundle-hash layer instead.
    let vfs = BundleBacked::new(Bundle::new());
    assert!(vfs.project_name_hint().is_none());
}
