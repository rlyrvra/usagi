//! cli/export/tests.rs (v2.0)
//!
//! The PE subsystem patch (byte-exact, plus both rejection paths), web-shell
//! override precedence, canvas-dims scaling and substitution, and the naming
//! helpers. 19 tests, moved verbatim from the inline module; the PE builder
//! helper moves with them.
use super::*;
use tempfile::tempdir;

/// Builds a minimal byte buffer that's just-enough-PE for
/// `patch_windows_subsystem_to_gui` to traverse: DOS header with
/// `e_lfanew` pointing at the PE signature, COFF File Header,
/// and an Optional Header padded out past the subsystem field.
fn build_minimal_pe_with_subsystem(value: u16) -> (Vec<u8>, usize) {
    let pe_offset: usize = 0x80;
    let mut bytes = vec![0u8; pe_offset + 4 + 20 + 0x46];
    bytes[0] = b'M';
    bytes[1] = b'Z';
    bytes[0x3C..0x40].copy_from_slice(&(pe_offset as u32).to_le_bytes());
    bytes[pe_offset..pe_offset + 4].copy_from_slice(b"PE\0\0");
    let subsystem_offset = pe_offset + 4 + 20 + 0x44;
    bytes[subsystem_offset..subsystem_offset + 2].copy_from_slice(&value.to_le_bytes());
    (bytes, subsystem_offset)
}

#[test]
fn patch_windows_subsystem_to_gui_flips_subsystem_byte() {
    let dir = tempdir().unwrap();
    let exe = dir.path().join("fake.exe");
    let (bytes, subsystem_offset) = build_minimal_pe_with_subsystem(3);
    std::fs::write(&exe, &bytes).unwrap();
    patch_windows_subsystem_to_gui(&exe).unwrap();
    let patched = std::fs::read(&exe).unwrap();
    assert_eq!(patched[subsystem_offset], 0x02);
    assert_eq!(patched[subsystem_offset + 1], 0x00);
    // No other bytes touched.
    for (i, (a, b)) in bytes.iter().zip(patched.iter()).enumerate() {
        if i == subsystem_offset || i == subsystem_offset + 1 {
            continue;
        }
        assert_eq!(a, b, "byte {i} unexpectedly changed");
    }
}

#[test]
fn patch_windows_subsystem_rejects_non_pe_files() {
    let dir = tempdir().unwrap();
    let f = dir.path().join("not_a_pe");
    std::fs::write(&f, b"this is just text, not a PE binary").unwrap();
    let err = patch_windows_subsystem_to_gui(&f).unwrap_err();
    assert!(format!("{err}").contains("MZ"), "got: {err}");
}

#[test]
fn patch_windows_subsystem_rejects_truncated_pe() {
    let dir = tempdir().unwrap();
    let f = dir.path().join("truncated.exe");
    // Has MZ + e_lfanew but the file ends before the PE signature.
    let mut bytes = vec![0u8; 0x40];
    bytes[0] = b'M';
    bytes[1] = b'Z';
    bytes[0x3C..0x40].copy_from_slice(&0x100u32.to_le_bytes());
    std::fs::write(&f, &bytes).unwrap();
    let err = patch_windows_subsystem_to_gui(&f).unwrap_err();
    assert!(format!("{err}").contains("PE signature"), "got: {err}");
}

#[test]
fn web_shell_override_uses_explicit_flag_when_given() {
    let dir = tempdir().unwrap();
    let custom = dir.path().join("custom.html");
    std::fs::write(&custom, b"<!doctype html>").unwrap();
    let script = dir.path().join("main.lua");
    std::fs::write(&script, b"-- game").unwrap();
    let resolved = resolve_web_shell_override(&script, Some(custom.to_str().unwrap())).unwrap();
    assert_eq!(resolved.as_deref(), Some(custom.as_path()));
}

#[test]
fn web_shell_override_errors_when_explicit_flag_points_at_missing_file() {
    let dir = tempdir().unwrap();
    let script = dir.path().join("main.lua");
    std::fs::write(&script, b"-- game").unwrap();
    let err = resolve_web_shell_override(&script, Some("/nope/does-not-exist.html")).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("--web-shell"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn web_shell_override_auto_picks_up_sibling_shell_html() {
    let dir = tempdir().unwrap();
    let auto = dir.path().join("shell.html");
    std::fs::write(&auto, b"<!doctype html>").unwrap();
    let script = dir.path().join("main.lua");
    std::fs::write(&script, b"-- game").unwrap();
    let resolved = resolve_web_shell_override(&script, None).unwrap();
    assert_eq!(resolved.as_deref(), Some(auto.as_path()));
}

#[test]
fn web_shell_override_returns_none_when_no_flag_and_no_sibling() {
    let dir = tempdir().unwrap();
    let script = dir.path().join("main.lua");
    std::fs::write(&script, b"-- game").unwrap();
    let resolved = resolve_web_shell_override(&script, None).unwrap();
    assert!(resolved.is_none());
}

#[test]
fn web_canvas_dims_doubles_default_size() {
    let (w, h) = web_canvas_dims(crate::config::Resolution::DEFAULT);
    assert_eq!((w, h), (640, 360));
}

#[test]
fn web_canvas_dims_doubles_at_or_below_threshold() {
    let r = crate::config::Resolution { w: 640.0, h: 360.0 };
    assert_eq!(web_canvas_dims(r), (1280, 720));
    let r = crate::config::Resolution { w: 180.0, h: 320.0 };
    assert_eq!(web_canvas_dims(r), (360, 640));
    let r = crate::config::Resolution { w: 160.0, h: 90.0 };
    assert_eq!(web_canvas_dims(r), (320, 180));
}

#[test]
fn web_canvas_dims_passes_through_above_threshold() {
    let r = crate::config::Resolution { w: 800.0, h: 450.0 };
    assert_eq!(web_canvas_dims(r), (800, 450));
    let r = crate::config::Resolution {
        w: 1280.0,
        h: 720.0,
    };
    assert_eq!(web_canvas_dims(r), (1280, 720));
}

#[test]
fn stage_web_shell_substitutes_canvas_dims() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("shell.html");
    let dst = dir.path().join("index.html");
    std::fs::write(
        &src,
        r#"<canvas id="canvas" width="640" height="360"></canvas>"#,
    )
    .unwrap();
    let r = crate::config::Resolution { w: 480.0, h: 270.0 };
    stage_web_shell(&src, &dst, r, "My Game").unwrap();
    let written = std::fs::read_to_string(&dst).unwrap();
    assert!(
        written.contains(r#"width="960" height="540""#),
        "got: {written}"
    );
    assert!(
        !written.contains(r#"width="640" height="360""#),
        "old dims should be gone: {written}"
    );
}

#[test]
fn stage_web_shell_substitutes_title_with_game_name() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("shell.html");
    let dst = dir.path().join("index.html");
    std::fs::write(
        &src,
        r#"<!doctype html><html><head><title>Usagi</title></head></html>"#,
    )
    .unwrap();
    stage_web_shell(&src, &dst, crate::config::Resolution::DEFAULT, "Snake").unwrap();
    let written = std::fs::read_to_string(&dst).unwrap();
    assert!(written.contains("<title>Snake</title>"), "got: {written}");
    assert!(!written.contains("<title>Usagi</title>"), "got: {written}");
}

#[test]
fn stage_web_shell_passes_through_custom_shell_without_default_dims_or_title() {
    // A user shell that doesn't include the default canvas dims or
    // title placeholder should be written verbatim aside from
    // requested substitutions that don't match. Users running their
    // own HTML are responsible for their markup.
    let dir = tempdir().unwrap();
    let src = dir.path().join("shell.html");
    let dst = dir.path().join("index.html");
    let original = r#"<canvas id="canvas" width="800" height="450"></canvas><title>Custom</title>"#;
    std::fs::write(&src, original).unwrap();
    let r = crate::config::Resolution::DEFAULT;
    stage_web_shell(&src, &dst, r, "My Game").unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), original);
}

#[test]
fn target_produces_web_table() {
    assert!(target_produces_web(ExportTarget::All));
    assert!(target_produces_web(ExportTarget::Web));
    assert!(!target_produces_web(ExportTarget::Bundle));
    assert!(!target_produces_web(ExportTarget::Linux));
    assert!(!target_produces_web(ExportTarget::LinuxAarch64));
    assert!(!target_produces_web(ExportTarget::Macos));
    assert!(!target_produces_web(ExportTarget::Windows));
    assert!(!target_produces_web(ExportTarget::Host));
}

#[test]
fn host_platform_string_matches_env() {
    let s = host_platform_string();
    assert!(s.contains('-'), "expected <os>-<arch>, got {s}");
    assert!(s.starts_with(std::env::consts::OS));
    assert!(s.ends_with(std::env::consts::ARCH));
}

#[test]
fn path_name_hint_uses_parent_for_main_lua() {
    let p = Path::new("examples/snake/main.lua");
    assert_eq!(path_name_hint(p), "snake");
}

#[test]
fn path_name_hint_uses_stem_for_flat_script() {
    let p = Path::new("examples/hello.lua");
    assert_eq!(path_name_hint(p), "hello");
}

#[test]
fn archive_name_from_url_preserves_known_extensions() {
    assert_eq!(
        archive_name_from_url("https://x.test/v1/usagi-1.0-linux-x86_64.tar.gz"),
        "usagi-1.0-linux-x86_64.tar.gz"
    );
    assert_eq!(
        archive_name_from_url("https://x.test/v1/usagi-1.0-windows-x86_64.zip"),
        "usagi-1.0-windows-x86_64.zip"
    );
}

#[test]
fn archive_name_from_url_falls_back_when_unrecognized() {
    assert_eq!(
        archive_name_from_url("https://x.test/blob"),
        "template.tar.gz"
    );
}
