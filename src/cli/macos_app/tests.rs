//! cli/macos_app/tests.rs (v2.0)
//!
//! Bundle tree shape, display-vs-slug naming, plist identity/icon keys,
//! PkgInfo, and XML escaping. 8 tests, moved verbatim from the inline module.
use super::*;
use tempfile::tempdir;

#[test]
fn stage_app_layout_creates_expected_tree_and_returns_binary_path() {
    let dir = tempdir().unwrap();
    let exe_path =
        stage_app_layout(dir.path(), "snake", "snake", "com.usagiengine.snake", None).unwrap();
    let app = dir.path().join("snake.app");
    assert!(app.is_dir(), "snake.app/ should exist");
    assert!(app.join("Contents").is_dir());
    assert!(app.join("Contents/MacOS").is_dir());
    assert!(app.join("Contents/Info.plist").is_file());
    assert!(app.join("Contents/PkgInfo").is_file());
    assert_eq!(exe_path, app.join("Contents/MacOS/snake"));
    assert!(
        !exe_path.exists(),
        "binary not staged yet — caller fuses into it"
    );
}

#[test]
fn stage_app_layout_uses_display_for_app_dir_and_slug_for_binary() {
    let dir = tempdir().unwrap();
    let exe_path = stage_app_layout(
        dir.path(),
        "Sprite Example",
        "sprite-example",
        "com.usagiengine.sprite-example",
        None,
    )
    .unwrap();
    let app = dir.path().join("Sprite Example.app");
    assert!(
        app.is_dir(),
        "bundle dir should use the display name with spaces"
    );
    assert_eq!(
        exe_path,
        app.join("Contents/MacOS/sprite-example"),
        "binary inside the bundle should use the slug"
    );
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    assert!(
        plist.contains("<key>CFBundleExecutable</key>\n    <string>sprite-example</string>"),
        "CFBundleExecutable must match the on-disk binary filename"
    );
    assert!(
        plist.contains("<key>CFBundleName</key>\n    <string>Sprite Example</string>"),
        "CFBundleName carries the display name"
    );
}

#[test]
fn stage_app_layout_writes_caller_supplied_bundle_id_into_plist() {
    let dir = tempdir().unwrap();
    stage_app_layout(dir.path(), "snake", "snake", "com.test.snake", None).unwrap();
    let plist =
        std::fs::read_to_string(dir.path().join("snake.app/Contents/Info.plist")).unwrap();
    assert!(
        plist.contains("<string>com.test.snake</string>"),
        "got: {plist}"
    );
}

#[test]
fn pkginfo_has_appl_type_and_no_creator_code() {
    let dir = tempdir().unwrap();
    stage_app_layout(dir.path(), "x", "x", "com.usagiengine.x", None).unwrap();
    let pkg = std::fs::read(dir.path().join("x.app/Contents/PkgInfo")).unwrap();
    assert_eq!(pkg, b"APPL????");
}

#[test]
fn stage_app_layout_writes_icns_and_references_it_when_supplied() {
    let dir = tempdir().unwrap();
    let fake_icns = b"icns\x00\x00\x00\x08";
    stage_app_layout(
        dir.path(),
        "snake",
        "snake",
        "com.test.snake",
        Some(fake_icns),
    )
    .unwrap();
    let icns_path = dir.path().join("snake.app/Contents/Resources/AppIcon.icns");
    assert!(icns_path.is_file(), "AppIcon.icns should be written");
    assert_eq!(std::fs::read(&icns_path).unwrap(), fake_icns);
    let plist =
        std::fs::read_to_string(dir.path().join("snake.app/Contents/Info.plist")).unwrap();
    assert!(
        plist.contains("CFBundleIconFile"),
        "plist should reference the icon file: {plist}"
    );
    assert!(plist.contains("<string>AppIcon</string>"));
}

#[test]
fn info_plist_omits_icon_key_when_no_icns_supplied() {
    let xml = info_plist_xml("snake", "snake", "com.usagiengine.snake", false);
    assert!(!xml.contains("CFBundleIconFile"), "got: {xml}");
}

#[test]
fn info_plist_includes_required_keys_and_substituted_values() {
    let xml = info_plist_xml("snake", "snake", "com.usagiengine.snake", false);
    for key in [
        "CFBundleExecutable",
        "CFBundleIdentifier",
        "CFBundleName",
        "CFBundlePackageType",
        "CFBundleShortVersionString",
        "CFBundleVersion",
        "LSMinimumSystemVersion",
        "NSHighResolutionCapable",
    ] {
        assert!(xml.contains(key), "missing key {key} in plist");
    }
    assert!(xml.contains("<string>snake</string>"));
    assert!(xml.contains("<string>com.usagiengine.snake</string>"));
}

#[test]
fn info_plist_escapes_xml_special_chars_in_name() {
    let xml = info_plist_xml("R&D <demo>", "rd-demo", "com.usagiengine.rd-demo", false);
    assert!(xml.contains("R&amp;D &lt;demo&gt;"), "got: {xml}");
    assert!(!xml.contains("R&D"), "raw ampersand should be escaped");
}