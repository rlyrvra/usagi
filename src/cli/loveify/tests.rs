//! cli/loveify/tests.rs (v2.0)
//!
//! The three refusal paths, shim/conf/font drop-in, the compound-op transform,
//! and the root-only scope of the skip list. 9 tests, moved verbatim from the
//! inline module.
use super::*;
use tempfile::tempdir;

#[test]
fn refuses_when_destination_exists() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    let dst = tmp.path().join("dst");
    fs::create_dir(&dst).unwrap();
    let err = run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap_err();
    assert!(err.contains("already exists"), "got: {err}");
}

#[test]
fn refuses_when_destination_is_inside_source() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    // dst nested under src, as with `usagi loveify . love_example`.
    let dst = src.join("love_example");
    let err = run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap_err();
    assert!(err.contains("inside the source"), "got: {err}");
    assert!(!dst.exists(), "nothing should be written");
}

#[test]
fn refuses_when_source_lacks_main_lua() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    // No main.lua written.
    let dst = tmp.path().join("dst");
    let err = run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap_err();
    assert!(err.contains("no main.lua"), "got: {err}");
}

#[test]
fn copies_main_and_drops_shim_files() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    assert!(dst.join("main.lua").exists());
    assert!(dst.join("usagi_shim.lua").exists());
    assert!(dst.join("conf.lua").exists());
    // No source font.png → default monogram should land.
    assert!(dst.join("font.png").exists());
    let main = fs::read_to_string(dst.join("main.lua")).unwrap();
    assert!(
        main.starts_with("require \"usagi_shim\""),
        "main.lua should start with require; got:\n{main}"
    );
}

#[test]
fn preserves_user_font_png_when_present() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    let user_font = b"USER FONT BYTES";
    fs::write(src.join("font.png"), user_font).unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    let out_font = fs::read(dst.join("font.png")).unwrap();
    assert_eq!(out_font, user_font, "user's font.png should be preserved");
}

#[test]
fn applies_compound_assignment_transform() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("main.lua"),
        b"function _update(dt)\n  State.t += dt\nend\n",
    )
    .unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    let main = fs::read_to_string(dst.join("main.lua")).unwrap();
    assert!(
        main.contains("State.t = State.t + (dt)"),
        "compound op should be rewritten; got:\n{main}"
    );
}

#[test]
fn skips_top_level_usagi_dirs() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir_all(src.join("export")).unwrap();
    fs::create_dir_all(src.join("meta")).unwrap();
    fs::create_dir_all(src.join(".git")).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    fs::write(src.join("export/build.zip"), b"ZIP").unwrap();
    fs::write(src.join("meta/usagi.lua"), b"-- stubs").unwrap();
    fs::write(src.join(".git/HEAD"), b"ref").unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    assert!(!dst.join("export").exists(), "export/ should be skipped");
    assert!(!dst.join("meta").exists(), "meta/ should be skipped");
    assert!(!dst.join(".git").exists(), ".git/ should be skipped");
    assert!(dst.join("main.lua").exists());
}

#[test]
fn does_not_skip_dirs_named_export_at_nested_paths() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    // A nested data/export/ should be copied even though the
    // top-level `export/` is in the skip list.
    fs::create_dir_all(src.join("data/export")).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    fs::write(src.join("data/export/level.json"), b"{}").unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    assert!(
        dst.join("data/export/level.json").exists(),
        "nested data/export/ should still be copied"
    );
}

#[test]
fn copies_nested_assets() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir_all(src.join("sfx")).unwrap();
    fs::create_dir_all(src.join("data")).unwrap();
    fs::write(src.join("main.lua"), b"function _draw() end\n").unwrap();
    fs::write(src.join("sfx/jump.wav"), b"WAV_BYTES").unwrap();
    fs::write(src.join("data/levels.json"), b"{\"hi\":1}").unwrap();
    let dst = tmp.path().join("dst");
    run(src.to_str().unwrap(), dst.to_str().unwrap()).unwrap();
    assert_eq!(fs::read(dst.join("sfx/jump.wav")).unwrap(), b"WAV_BYTES");
    assert_eq!(
        fs::read(dst.join("data/levels.json")).unwrap(),
        b"{\"hi\":1}"
    );
}

#[test]
fn shim_source_compiles_as_one_chunk() {
    // The shim ships as a single require-able chunk: a syntax error
    // anywhere breaks every loveified project at boot. Compile the real
    // file through the engine's own Lua - load-only, never executed (the
    // shim body expects love.* globals it does not have here).
    //
    // P1 (docs/0114): the monolith moved to legacy/ as the behavior
    // oracle; this command still ships it verbatim until the alias flip.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/shims/loveify/legacy/usagi_shim_v2.18.lua");
    let source = fs::read_to_string(&path).unwrap();
    let lua = mlua::Lua::new();
    lua.load(source)
        .into_function()
        .expect("usagi_shim.lua must compile as one chunk");
}
