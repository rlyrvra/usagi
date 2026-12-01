//! core/vfs/bundle/tests.rs (v2.0)
//!
//! Format round-trips, project gathering rules (meta/dotfile exclusion, entry
//! rename, data depth), and exe fusing. 13 tests.

use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn roundtrip_preserves_files() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"print('hi')".to_vec());
    b.insert("sprites.png", vec![0x89, 0x50, 0x4E, 0x47]);
    b.insert("sfx/jump.wav", vec![1, 2, 3, 4, 5]);
    let mut buf = Vec::new();
    b.serialize(&mut buf).unwrap();
    let decoded = Bundle::deserialize(&mut Cursor::new(&buf)).unwrap();
    assert_eq!(decoded.get("main.lua"), Some(b"print('hi')".as_slice()));
    assert_eq!(
        decoded.get("sprites.png"),
        Some([0x89, 0x50, 0x4E, 0x47].as_slice())
    );
    assert_eq!(
        decoded.get("sfx/jump.wav"),
        Some([1, 2, 3, 4, 5].as_slice())
    );
    assert_eq!(decoded.file_count(), 3);
}

#[test]
fn deserialize_rejects_non_bundle_bytes() {
    let garbage = b"this is not a bundle at all";
    assert!(Bundle::deserialize(&mut Cursor::new(garbage)).is_err());
}

#[test]
fn from_project_picks_up_script_sprites_and_sfx() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"function _init() end").unwrap();
    fs::write(root.join("sprites.png"), b"fake png").unwrap();
    fs::create_dir(root.join("sfx")).unwrap();
    fs::write(root.join("sfx/jump.wav"), b"fake wav").unwrap();
    fs::write(root.join("sfx/coin.wav"), b"fake wav 2").unwrap();
    fs::write(root.join("sfx/notes.txt"), b"ignored").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert_eq!(
        bundle.get("main.lua"),
        Some(b"function _init() end".as_slice())
    );
    assert_eq!(bundle.get("sprites.png"), Some(b"fake png".as_slice()));
    assert!(bundle.get("sfx/jump.wav").is_some());
    assert!(bundle.get("sfx/coin.wav").is_some());
    assert!(bundle.get("sfx/notes.txt").is_none());
}

#[test]
fn from_project_picks_up_sibling_and_nested_lua_modules() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"-- main").unwrap();
    fs::write(root.join("enemies.lua"), b"-- enemies").unwrap();
    fs::create_dir_all(root.join("world")).unwrap();
    fs::write(root.join("world/tiles.lua"), b"-- tiles").unwrap();
    fs::create_dir_all(root.join(".zed")).unwrap();
    fs::write(root.join(".zed/secret.lua"), b"-- secret").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert_eq!(bundle.get("main.lua"), Some(b"-- main".as_slice()));
    assert_eq!(bundle.get("enemies.lua"), Some(b"-- enemies".as_slice()));
    assert_eq!(bundle.get("world/tiles.lua"), Some(b"-- tiles".as_slice()));
    assert!(bundle.get(".zed/secret.lua").is_none());
}

#[test]
fn from_project_excludes_meta_marked_files() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"-- main").unwrap();
    fs::create_dir_all(root.join("meta")).unwrap();
    fs::write(
        root.join("meta/usagi.lua"),
        b"---@meta\nfunction gfx.clear(c) end\n",
    )
    .unwrap();
    // The rule is the marker, not the directory name.
    fs::write(root.join("local_stubs.lua"), b"---@meta\nlocal _ = 1\n").unwrap();
    fs::write(root.join("util.lua"), b"return {}").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert!(bundle.get("meta/usagi.lua").is_none());
    assert!(bundle.get("local_stubs.lua").is_none());
    assert_eq!(bundle.get("util.lua"), Some(b"return {}".as_slice()));
}

#[test]
fn from_project_renames_alt_script_to_main_without_duplicating() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("game.lua"), b"-- game").unwrap();
    fs::write(root.join("util.lua"), b"-- util").unwrap();
    let bundle = Bundle::from_project(&root.join("game.lua")).unwrap();
    assert_eq!(bundle.get("main.lua"), Some(b"-- game".as_slice()));
    assert!(
        bundle.get("game.lua").is_none(),
        "entry script should not be double-inserted under its source name"
    );
    assert_eq!(bundle.get("util.lua"), Some(b"-- util".as_slice()));
}

#[test]
fn from_project_picks_up_shader_sources() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"-- main").unwrap();
    fs::create_dir(root.join("shaders")).unwrap();
    fs::write(root.join("shaders/crt.fs"), b"// frag").unwrap();
    fs::write(root.join("shaders/crt_es.fs"), b"// frag es").unwrap();
    fs::write(root.join("shaders/wave.vs"), b"// vert").unwrap();
    fs::write(root.join("shaders/notes.txt"), b"ignored").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert_eq!(bundle.get("shaders/crt.fs"), Some(b"// frag".as_slice()));
    assert_eq!(
        bundle.get("shaders/crt_es.fs"),
        Some(b"// frag es".as_slice())
    );
    assert_eq!(bundle.get("shaders/wave.vs"), Some(b"// vert".as_slice()));
    assert!(bundle.get("shaders/notes.txt").is_none());
}

#[test]
fn from_project_works_without_optional_assets() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("game.lua"), b"-- minimal").unwrap();
    let bundle = Bundle::from_project(&root.join("game.lua")).unwrap();
    assert_eq!(bundle.get("main.lua"), Some(b"-- minimal".as_slice()));
    assert!(bundle.get("sprites.png").is_none());
    assert_eq!(bundle.file_count(), 1);
}

#[test]
fn from_project_picks_up_data_files_at_any_depth() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("data/levels")).unwrap();
    fs::write(root.join("data/config.json"), br#"{"hp":3}"#).unwrap();
    fs::write(root.join("data/notes.txt"), b"hello").unwrap();
    fs::write(root.join("data/grid.csv"), b"1,2,3\n4,5,6").unwrap();
    fs::write(root.join("data/levels/01.json"), b"[1]").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert_eq!(
        bundle.get("data/config.json"),
        Some(b"{\"hp\":3}".as_slice())
    );
    assert_eq!(bundle.get("data/notes.txt"), Some(b"hello".as_slice()));
    assert_eq!(
        bundle.get("data/grid.csv"),
        Some(b"1,2,3\n4,5,6".as_slice())
    );
    assert_eq!(bundle.get("data/levels/01.json"), Some(b"[1]".as_slice()));
}

#[test]
fn from_project_skips_dotfiles_under_data() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), b"").unwrap();
    fs::create_dir_all(root.join("data/.cache")).unwrap();
    fs::write(root.join("data/.swp"), b"swap").unwrap();
    fs::write(root.join("data/.cache/blob"), b"cache").unwrap();
    fs::write(root.join("data/real.json"), b"{}").unwrap();
    let bundle = Bundle::from_project(&root.join("main.lua")).unwrap();
    assert_eq!(bundle.get("data/real.json"), Some(b"{}".as_slice()));
    assert!(bundle.get("data/.swp").is_none());
    assert!(bundle.get("data/.cache/blob").is_none());
}

#[test]
fn write_and_load_standalone_roundtrip() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("game.usagi");
    let mut b = Bundle::new();
    b.insert("main.lua", b"print('hi')".to_vec());
    b.insert("sfx/jump.wav", vec![1, 2, 3]);
    b.write_to_path(&path).unwrap();
    let loaded = Bundle::load_from_path(&path).unwrap();
    assert_eq!(loaded.get("main.lua"), Some(b"print('hi')".as_slice()));
    assert_eq!(loaded.get("sfx/jump.wav"), Some([1, 2, 3].as_slice()));
    assert_eq!(loaded.file_count(), 2);
}

#[test]
fn load_from_path_rejects_garbage_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("not-a-bundle");
    fs::write(&path, b"hello world").unwrap();
    assert!(Bundle::load_from_path(&path).is_err());
}

#[test]
fn fuse_and_load_from_exe_roundtrip() {
    let dir = TempDir::new().unwrap();
    let base = dir.path().join("base");
    fs::write(&base, b"FAKE_EXE_CONTENT").unwrap();
    let mut bundle = Bundle::new();
    bundle.insert("main.lua", b"print(1)".to_vec());
    bundle.insert("sfx/a.wav", vec![9, 8, 7]);
    let fused = dir.path().join("fused");
    bundle.fuse(&base, &fused).unwrap();

    let fused_bytes = fs::read(&fused).unwrap();
    assert!(fused_bytes.starts_with(b"FAKE_EXE_CONTENT"));

    // Recover the same way the runtime does: last 16 bytes, magic, seek back.
    let size = fused_bytes.len();
    let footer = &fused_bytes[size - 16..];
    assert_eq!(&footer[8..16], EXE_MAGIC);
    let bundle_size = u64::from_le_bytes(footer[0..8].try_into().unwrap()) as usize;
    let bundle_start = size - 16 - bundle_size;
    let bundle_bytes = &fused_bytes[bundle_start..size - 16];
    let recovered = Bundle::deserialize(&mut Cursor::new(bundle_bytes)).unwrap();
    assert_eq!(recovered.get("main.lua"), Some(b"print(1)".as_slice()));
    assert_eq!(recovered.get("sfx/a.wav"), Some([9, 8, 7].as_slice()));
}
