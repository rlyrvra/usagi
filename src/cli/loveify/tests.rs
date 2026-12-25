//! cli/loveify/tests.rs (v3.0)
//!
//! The alias flip (docs/0114 P5): `usagi loveify` is the love2d target
//! pack under its historical name. The refusal paths, the non-invasive
//! writes, and the package shape are the builder's contracts (covered in
//! `cli/shim/tests.rs`); what is proven here is the delegation itself and
//! the two things the alias must keep doing: leave main.lua untouched,
//! and refuse non-projects before writing anything.
use super::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn alias_packs_the_love2d_package_in_place() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("game");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("main.lua"),
        b"function _draw() gfx.px(1, 2, 9) end\n",
    )
    .unwrap();
    run(src.to_str().unwrap(), None).unwrap();
    // The new package shape: bootstrap + core + the used domains + compat.
    assert!(src.join("usagi_shim/init.lua").exists());
    assert!(src.join("usagi_shim/core.lua").exists());
    assert!(src.join("usagi_shim/domains/gfx.lua").exists());
    assert!(src.join("lib/compat.lua").exists());
    assert!(src.join("syntax_conversion.md").exists());
    // The retired invasive artifacts are gone for good.
    assert!(!src.join("usagi_shim.lua").exists());
    // main.lua untouched: the user adds the require lines per the guide.
    assert_eq!(
        fs::read_to_string(src.join("main.lua")).unwrap(),
        "function _draw() gfx.px(1, 2, 9) end\n"
    );
}

#[test]
fn alias_explicit_dst_still_works_on_an_existing_project_copy() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("game");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("main.lua"),
        b"function _draw() gfx.px(1, 2, 9) end\n",
    )
    .unwrap();
    // The non-invasive flow packs ON TOP of a project: copy first, pack
    // the copy (the old flow's copy step became the user's cp).
    let dst = tmp.path().join("port");
    fs::create_dir(&dst).unwrap();
    fs::write(
        dst.join("main.lua"),
        b"function _draw() gfx.px(1, 2, 9) end\n",
    )
    .unwrap();
    run(src.to_str().unwrap(), Some(dst.to_str().unwrap())).unwrap();
    assert!(dst.join("usagi_shim/core.lua").exists());
    // The source stays shim-free when a dst is given.
    assert!(!src.join("usagi_shim").exists());
}

#[test]
fn alias_refuses_a_non_project_before_writing() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("empty");
    fs::create_dir(&src).unwrap();
    let err = run(src.to_str().unwrap(), None).unwrap_err();
    assert!(err.contains("no main.lua"), "got: {err}");
    assert!(
        !src.join("usagi_shim").exists(),
        "nothing written on refusal"
    );
}

#[test]
fn alias_repack_is_idempotent() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("game");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("main.lua"),
        b"function _draw() gfx.px(1, 2, 9) end\n",
    )
    .unwrap();
    run(src.to_str().unwrap(), None).unwrap();
    let manifest_before = fs::read(src.join("usagi_shim/manifest.json")).unwrap();
    run(src.to_str().unwrap(), None).unwrap();
    assert_eq!(
        manifest_before,
        fs::read(src.join("usagi_shim/manifest.json")).unwrap()
    );
}

#[test]
fn legacy_monolith_still_compiles_as_the_oracle() {
    // The v2.18 monolith moved to legacy/ as the behavior oracle (0114 P1)
    // and retired from shipping (P5), but it stays the reference the split
    // package is diffed against - so it must keep compiling as one chunk.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/shims/loveify/legacy/usagi_shim_v2.18.lua");
    let source = fs::read_to_string(&path).unwrap();
    let lua = mlua::Lua::new();
    lua.load(source)
        .into_function()
        .expect("legacy usagi_shim_v2.18.lua must compile as one chunk");
}
