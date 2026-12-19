//! cli/export/tests.rs (v2.4)
//!
//! The PE subsystem patch (byte-exact, plus both rejection paths), web-shell
//! override precedence, canvas-dims scaling and substitution, and the naming
//! helpers. Moved verbatim from the inline module; the PE builder helper
//! moves with them. v2.1 adds the Android helper tests (package-part
//! sanitizing, manifest shape, default APK output name). v2.2 adds the
//! launch-fix tests: a minimal just-enough-ELF64 builder for the NEEDED
//! scanner, the Android system-lib allowlist, and the sysroot staging of
//! `libc++_shared.so`. v2.4 fixes the two sysroot-staging tests to build
//! their fixture sysroot under the *host* tag the code actually probes
//! (`android_host_tag()`), which makes them pass on Windows/macOS hosts
//! too — the v2.2 fixtures hard-coded `linux-x86_64`, so the suite failed
//! on every non-Linux machine without an NDK. Adds the v4.4 android
//! manifest tests (orientation, versions, targetSdk) and the template
//! system-only NEEDED guard.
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
    let p = Path::new("examples/games/snake/main.lua");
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

// ==================== Android helpers (v2.1) ====================

#[test]
fn java_package_part_sanitizes_invalid_bytes() {
    assert_eq!(sanitize_java_package_part("spr"), "spr");
    assert_eq!(sanitize_java_package_part("Snake-Game!"), "snake_game_");
    assert_eq!(sanitize_java_package_part("Space Quest 2"), "space_quest_2");
}

#[test]
fn java_package_part_prefixes_leading_digit() {
    assert_eq!(sanitize_java_package_part("2048"), "_2048");
    assert_eq!(sanitize_java_package_part("1v1-arena"), "_1v1_arena");
}

#[test]
fn java_package_part_falls_back_on_empty_slug() {
    assert_eq!(sanitize_java_package_part(""), "game");
    assert_eq!(sanitize_java_package_part("!!!"), "game");
}

#[test]
fn android_manifest_is_nativeactivity_shaped() {
    let name = crate::project_name::ProjectName::resolve(None, Some("spr"));
    let manifest = build_android_manifest(&name, None, None, None, ANDROID_TARGET_SDK);
    let package = manifest.package.expect("package set");
    assert_eq!(package, "com.usagi.spr");
    assert_eq!(manifest.sdk.min_sdk_version, Some(ANDROID_API_LEVEL));
    assert_eq!(manifest.sdk.target_sdk_version, Some(29));
    assert_eq!(manifest.version_code, Some(1));
    assert_eq!(manifest.version_name.as_deref(), Some("1.0"));
    assert_eq!(manifest.application.has_code, Some(false));
    let activity = &manifest.application.activities[0];
    assert_eq!(activity.name.as_deref(), Some("android.app.NativeActivity"));
    assert_eq!(activity.exported, Some(true));
    let lib = &activity.meta_data[0];
    assert_eq!(lib.name, "android.app.lib_name");
    assert_eq!(lib.value, "usagi");
    let filter = &activity.intent_filters[0];
    assert_eq!(filter.actions, vec!["android.intent.action.MAIN"]);
    assert_eq!(filter.categories, vec!["android.intent.category.LAUNCHER"]);
}

#[test]
fn android_manifest_orientation_lock_is_per_game() {
    // Wave-2 A1: `screen_orientation = portrait` in usagi.conf becomes the
    // activity's android:screenOrientation; unset omits the attribute so
    // the activity follows the sensor exactly like every prior release.
    let name = crate::project_name::ProjectName::resolve(None, Some("spr"));
    let portrait = build_android_manifest(&name, Some("portrait"), None, None, ANDROID_TARGET_SDK);
    let activity = &portrait.application.activities[0];
    assert_eq!(activity.orientation.as_deref(), Some("portrait"));

    let landscape = build_android_manifest(
        &name,
        Some("sensorLandscape"),
        None,
        None,
        ANDROID_TARGET_SDK,
    );
    assert_eq!(
        landscape.application.activities[0].orientation.as_deref(),
        Some("sensorLandscape")
    );

    let sensor = build_android_manifest(&name, None, None, None, ANDROID_TARGET_SDK);
    assert_eq!(sensor.application.activities[0].orientation, None);
}

#[test]
fn android_manifest_carries_conf_versions_and_target_sdk() {
    // Wave-2 C3 + C1: conf-driven version fields, and targetSdk 30 once the
    // launcher icon (resources.arsc) ships.
    let name = crate::project_name::ProjectName::resolve(None, Some("spr"));
    let manifest = build_android_manifest(
        &name,
        None,
        Some(7),
        Some("1.1.0"),
        ANDROID_TARGET_SDK_WITH_RES,
    );
    assert_eq!(manifest.version_code, Some(7));
    assert_eq!(manifest.version_name.as_deref(), Some("1.1.0"));
    assert_eq!(manifest.sdk.target_sdk_version, Some(30));
}

#[test]
fn android_template_guard_rejects_dynamic_cxx_runtime() {
    // Wave-2 C4: template mode has no sysroot to stage libc++_shared.so
    // from, so a template cdylib with that NEEDED is a hard error pointing
    // at -static-libstdc++.
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_needed(&["liblog.so", "libc++_shared.so"]),
    )
    .unwrap();
    let err = require_system_only_needed(&so).unwrap_err();
    assert!(format!("{err}").contains("static-libstdc++"), "got: {err}");

    // A system-only NEEDED list passes the guard.
    let ok = dir.path().join("ok.so");
    std::fs::write(&ok, build_minimal_elf64_with_needed(&["liblog.so"])).unwrap();
    require_system_only_needed(&ok).unwrap();
}

#[test]
fn android_target_defaults_to_apk_output() {
    let name = crate::project_name::ProjectName::resolve(None, Some("spr"));
    assert_eq!(
        default_output_path(&name, ExportTarget::Android),
        PathBuf::from("spr-android.apk")
    );
}

/// v4.6: `--target all`'s android leg packs the APK inside the export dir
/// under the same basename `--target android` uses. Mirrors the join the
/// `export_all` android leg performs (`out_dir/{slug}-android.apk`), so the
/// two paths can never drift apart.
#[test]
fn all_target_android_leg_matches_the_android_output_name() {
    let name = crate::project_name::ProjectName::resolve(None, Some("spr"));
    let out_dir = default_output_path(&name, ExportTarget::All);
    assert_eq!(out_dir, PathBuf::from("export"));
    let apk = out_dir.join(format!("{}-android.apk", name.slug()));
    assert_eq!(
        apk.file_name(),
        default_output_path(&name, ExportTarget::Android).file_name()
    );
}

/// Builds a minimal just-enough-ELF64 for `elf_needed_so_names`: header with
/// `e_phoff` pointing at two program headers (one PT_LOAD covering the whole
/// file so every vaddr maps 1:1 to its file offset, one PT_DYNAMIC over the
/// dynamic array), the dynamic array itself, and the string table after it.
fn build_minimal_elf64_with_needed(names: &[&str]) -> Vec<u8> {
    let phoff: usize = 64;
    let dyn_off: usize = phoff + 2 * 56;
    let dyn_entries = names.len() + 3; // NEEDEDs + STRTAB + STRSZ + NULL
    let strtab: usize = dyn_off + dyn_entries * 16;

    let mut names_blob: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    for name in names {
        offsets.push(names_blob.len());
        names_blob.extend_from_slice(name.as_bytes());
        names_blob.push(0);
    }
    let strsz = names_blob.len();
    let file_len = strtab + strsz;

    let mut b = vec![0u8; file_len];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 2; // ELFCLASS64
    b[5] = 1; // little-endian
    b[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
    b[18..20].copy_from_slice(&183u16.to_le_bytes()); // EM_AARCH64
    b[32..40].copy_from_slice(&(phoff as u64).to_le_bytes()); // e_phoff
    b[54..56].copy_from_slice(&56u16.to_le_bytes()); // e_phentsize
    b[56..58].copy_from_slice(&2u16.to_le_bytes()); // e_phnum

    // PT_LOAD: vaddr 0, filesz = whole file, offset 0.
    let load = phoff;
    b[load..load + 4].copy_from_slice(&1u32.to_le_bytes());
    b[load + 8..load + 16].copy_from_slice(&0u64.to_le_bytes()); // p_offset
    b[load + 16..load + 24].copy_from_slice(&0u64.to_le_bytes()); // p_vaddr
    b[load + 32..load + 40].copy_from_slice(&(file_len as u64).to_le_bytes()); // p_filesz
    // PT_DYNAMIC over the dynamic array.
    let dynph = phoff + 56;
    b[dynph..dynph + 4].copy_from_slice(&2u32.to_le_bytes());
    b[dynph + 8..dynph + 16].copy_from_slice(&(dyn_off as u64).to_le_bytes());
    b[dynph + 16..dynph + 24].copy_from_slice(&(dyn_off as u64).to_le_bytes());
    b[dynph + 32..dynph + 40].copy_from_slice(&((dyn_entries * 16) as u64).to_le_bytes());

    let mut put = |idx: usize, tag: u64, val: u64| {
        let at = dyn_off + idx * 16;
        b[at..at + 8].copy_from_slice(&tag.to_le_bytes());
        b[at + 8..at + 16].copy_from_slice(&val.to_le_bytes());
    };
    for (i, off) in offsets.iter().enumerate() {
        put(i, 1, *off as u64); // DT_NEEDED
    }
    put(names.len(), 5, strtab as u64); // DT_STRTAB
    put(names.len() + 1, 10, strsz as u64); // DT_STRSZ
    put(names.len() + 2, 0, 0); // DT_NULL

    b[strtab..strtab + strsz].copy_from_slice(&names_blob);
    b
}

#[test]
fn elf_needed_scans_needed_entries_in_order() {
    let dir = tempdir().unwrap();
    let so = dir.path().join("lib.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_needed(&["libc.so", "libc++_shared.so", "liblog.so"]),
    )
    .unwrap();
    let needed = elf_needed_so_names(&so).unwrap();
    assert_eq!(needed, vec!["libc.so", "libc++_shared.so", "liblog.so"]);
}

#[test]
fn elf_needed_handles_empty_table() {
    let dir = tempdir().unwrap();
    let so = dir.path().join("lib.so");
    std::fs::write(&so, build_minimal_elf64_with_needed(&[])).unwrap();
    assert!(elf_needed_so_names(&so).unwrap().is_empty());
}

#[test]
fn elf_needed_rejects_non_elf_files() {
    let dir = tempdir().unwrap();
    let f = dir.path().join("not_elf");
    std::fs::write(&f, b"plain text, not a binary").unwrap();
    let err = elf_needed_so_names(&f).unwrap_err();
    assert!(format!("{err}").contains("not an ELF"), "got: {err}");
}

/// The ELF32 twin of `build_minimal_elf64_with_needed`: 52-byte header,
/// 32-byte program headers, 8-byte dynamic entries — the armeabi-v7a cdylib
/// shape the v4.2 scanner must accept.
fn build_minimal_elf32_with_needed(names: &[&str]) -> Vec<u8> {
    let phoff: usize = 52;
    let dyn_off: usize = phoff + 2 * 32;
    let dyn_entries = names.len() + 3;
    let strtab: usize = dyn_off + dyn_entries * 8;

    let mut names_blob: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    for name in names {
        offsets.push(names_blob.len());
        names_blob.extend_from_slice(name.as_bytes());
        names_blob.push(0);
    }
    let strsz = names_blob.len();
    let file_len = strtab + strsz;

    let mut b = vec![0u8; file_len];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 1; // ELFCLASS32
    b[5] = 1; // little-endian
    b[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
    b[18..20].copy_from_slice(&40u16.to_le_bytes()); // EM_ARM
    b[28..32].copy_from_slice(&(phoff as u32).to_le_bytes()); // e_phoff
    b[42..44].copy_from_slice(&32u16.to_le_bytes()); // e_phentsize
    b[44..46].copy_from_slice(&2u16.to_le_bytes()); // e_phnum

    let load = phoff;
    b[load..load + 4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
    b[load + 4..load + 8].copy_from_slice(&0u32.to_le_bytes()); // p_offset
    b[load + 8..load + 12].copy_from_slice(&0u32.to_le_bytes()); // p_vaddr
    b[load + 16..load + 20].copy_from_slice(&(file_len as u32).to_le_bytes()); // p_filesz
    let dynph = phoff + 32;
    b[dynph..dynph + 4].copy_from_slice(&2u32.to_le_bytes()); // PT_DYNAMIC
    b[dynph + 4..dynph + 8].copy_from_slice(&(dyn_off as u32).to_le_bytes());
    b[dynph + 8..dynph + 12].copy_from_slice(&(dyn_off as u32).to_le_bytes());
    b[dynph + 16..dynph + 20].copy_from_slice(&((dyn_entries * 8) as u32).to_le_bytes());

    let mut put = |idx: usize, tag: u32, val: u32| {
        let at = dyn_off + idx * 8;
        b[at..at + 4].copy_from_slice(&tag.to_le_bytes());
        b[at + 4..at + 8].copy_from_slice(&val.to_le_bytes());
    };
    for (i, off) in offsets.iter().enumerate() {
        put(i, 1, *off as u32); // DT_NEEDED
    }
    put(names.len(), 5, strtab as u32); // DT_STRTAB
    put(names.len() + 1, 10, strsz as u32); // DT_STRSZ
    put(names.len() + 2, 0, 0); // DT_NULL

    b[strtab..strtab + strsz].copy_from_slice(&names_blob);
    b
}

#[test]
fn elf_needed_accepts_elf32_for_armv7() {
    let dir = tempdir().unwrap();
    let so = dir.path().join("lib.so");
    std::fs::write(
        &so,
        build_minimal_elf32_with_needed(&["libc.so", "libc++_shared.so"]),
    )
    .unwrap();
    let needed = elf_needed_so_names(&so).unwrap();
    assert_eq!(needed, vec!["libc.so", "libc++_shared.so"]);
}

#[test]
fn elf_needed_rejects_big_endian() {
    let dir = tempdir().unwrap();
    let f = dir.path().join("ebf");
    let mut b = vec![0u8; 64];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 2;
    b[5] = 2; // EI_DATA = 2 (big-endian) — no Android target produces this.
    std::fs::write(&f, &b).unwrap();
    let err = elf_needed_so_names(&f).unwrap_err();
    assert!(format!("{err}").contains("unsupported ELF"), "got: {err}");
}

#[test]
fn elf_needed_rejects_program_headers_past_eof() {
    let dir = tempdir().unwrap();
    let f = dir.path().join("truncated.so");
    let mut b = vec![0u8; 64];
    b[0..4].copy_from_slice(b"\x7fELF");
    b[4] = 2;
    b[5] = 1;
    b[32..40].copy_from_slice(&0x1000u64.to_le_bytes()); // e_phoff past EOF
    b[56..58].copy_from_slice(&1u16.to_le_bytes()); // e_phnum = 1
    std::fs::write(&f, &b).unwrap();
    let err = elf_needed_so_names(&f).unwrap_err();
    assert!(format!("{err}").contains("past EOF"), "got: {err}");
}

#[test]
fn android_system_lib_table_covers_what_devices_ship() {
    for name in [
        "libc.so",
        "libm.so",
        "liblog.so",
        "libandroid.so",
        "libEGL.so",
        "libGLESv2.so",
    ] {
        assert!(is_android_system_lib(name), "{name} should be system");
    }
    for name in ["libc++_shared.so", "libunwind.so", "libfoo.so"] {
        assert!(!is_android_system_lib(name), "{name} must be packed");
    }
}

#[test]
fn stage_android_support_libs_pulls_from_ndk_sysroot() {
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_needed(&["liblog.so", "libc++_shared.so"]),
    )
    .unwrap();
    // The fixture sysroot must sit under the tag `stage_android_support_libs`
    // probes — `android_host_tag()` — not a hard-coded linux path. Using the
    // same fn the code uses keeps this hermetic on every host (v2.4).
    let sysroot_lib = dir
        .path()
        .join("ndk/toolchains/llvm/prebuilt")
        .join(android_host_tag())
        .join("sysroot/usr/lib/aarch64-linux-android");
    std::fs::create_dir_all(&sysroot_lib).unwrap();
    std::fs::write(sysroot_lib.join("libc++_shared.so"), b"fake lib").unwrap();

    let staged =
        stage_android_support_libs(&so, &dir.path().join("ndk"), &ANDROID_ABIS[0]).unwrap();
    assert_eq!(
        staged.len(),
        1,
        "system lib filtered, missing lib found: {staged:?}"
    );
    assert_eq!(staged[0].0, "libc++_shared.so");
    assert_eq!(staged[0].1, sysroot_lib.join("libc++_shared.so"));
}

#[test]
fn stage_android_support_libs_resolves_the_v7a_sysroot_triple() {
    // armeabi-v7a libs live under `arm-linux-androideabi`, not the Rust
    // triple `armv7-linux-androideabi` — the exact mismatch v4.2 encodes.
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(&so, build_minimal_elf32_with_needed(&["libc++_shared.so"])).unwrap();
    let sysroot_lib = dir
        .path()
        .join("ndk/toolchains/llvm/prebuilt")
        .join(android_host_tag())
        .join("sysroot/usr/lib/arm-linux-androideabi");
    std::fs::create_dir_all(&sysroot_lib).unwrap();
    std::fs::write(sysroot_lib.join("libc++_shared.so"), b"fake lib").unwrap();

    let staged =
        stage_android_support_libs(&so, &dir.path().join("ndk"), &ANDROID_ABIS[1]).unwrap();
    assert_eq!(staged.len(), 1);
    assert_eq!(staged[0].1, sysroot_lib.join("libc++_shared.so"));
}

#[test]
fn android_abi_table_covers_the_device_fleet() {
    // One APK installs on a device only if lib/<abi>/ matches one of its
    // ABIs: arm64 for modern devices, v7a for 32-bit phones incl. Android
    // Go, x86_64 for emulators (the Android 13 Go install refusal).
    let dirs: Vec<_> = ANDROID_ABIS
        .iter()
        .map(|a| a.target.android_abi())
        .collect();
    assert_eq!(dirs, vec!["arm64-v8a", "armeabi-v7a", "x86_64"]);
    let rust: Vec<_> = ANDROID_ABIS.iter().map(|a| a.rust_triple).collect();
    assert_eq!(
        rust,
        vec![
            "aarch64-linux-android",
            "armv7-linux-androideabi",
            "x86_64-linux-android"
        ]
    );
    let clang: Vec<_> = ANDROID_ABIS.iter().map(|a| a.clang_triple).collect();
    // The v7a NDK wrapper carries the `a` the Rust triple drops.
    assert_eq!(
        clang,
        vec![
            "aarch64-linux-android",
            "armv7a-linux-androideabi",
            "x86_64-linux-android"
        ]
    );
    let sysroot: Vec<_> = ANDROID_ABIS.iter().map(|a| a.sysroot_triple).collect();
    assert_eq!(
        sysroot,
        vec![
            "aarch64-linux-android",
            "arm-linux-androideabi",
            "x86_64-linux-android"
        ]
    );
}

#[test]
fn android_api_level_is_28() {
    // minSdk 28: Rust std references getrandom (API 28) on every android
    // target; a lower floor ships APKs that UnsatisfiedLinkError on
    // Android 7-8.x regardless of what the manifest promises.
    assert_eq!(ANDROID_API_LEVEL, 28);
}

#[test]
fn stage_android_support_libs_names_the_sysroot_when_lib_missing() {
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(&so, build_minimal_elf64_with_needed(&["libc++_shared.so"])).unwrap();
    let err = stage_android_support_libs(&so, &dir.path().join("empty-ndk"), &ANDROID_ABIS[0])
        .unwrap_err();
    assert!(format!("{err}").contains("libc++_shared.so"), "got: {err}");
}

/// ELF64 fixture with one PT_LOAD + PT_DYNAMIC carrying a dynsym whose
/// entries are all UNDEFINED (shndx = 0), counted via a DT_HASH table —
/// the minimal shape `elf_und_symbol_names` needs (v4.5).
fn build_minimal_elf64_with_und_hash(names: &[&str]) -> Vec<u8> {
    build_minimal_elf64_with_und(names, false)
}

/// Same fixture but counted via DT_GNU_HASH (NDK r27d-style, no DT_HASH) —
/// exercises the chain-walk fallback.
fn build_minimal_elf64_with_und_gnu_hash(names: &[&str]) -> Vec<u8> {
    build_minimal_elf64_with_und(names, true)
}

fn build_minimal_elf64_with_und(names: &[&str], gnu_hash: bool) -> Vec<u8> {
    let phoff: usize = 64;
    let symtab: usize = phoff + 2 * 56;
    let sym_count = names.len() + 1; // leading null symbol
    let symtab_len = sym_count * 24;
    let hash: usize = symtab + symtab_len;
    let strtab: usize = if gnu_hash {
        // GNU hash: header(16) + bloom(1×8) + buckets(1×4) + chains(count×4)
        hash + 16 + 8 + 4 + sym_count * 4
    } else {
        hash + 8 + 4 + sym_count * 4 // nbuckets=1, nchain=sym_count
    };
    let mut blob: Vec<u8> = Vec::new();
    // Offset 0 in a dynstr is the null-symbol placeholder (st_name == 0 is
    // skipped by the scanner), so pad the blob so real names start at >= 1.
    blob.push(0);
    let mut offs: Vec<usize> = Vec::new();
    for name in names {
        offs.push(blob.len());
        blob.extend_from_slice(name.as_bytes());
        blob.push(0);
    }
    let dynamic: usize = strtab + blob.len();
    let dyn_entries = 5usize; // SYMTAB, STRTAB, STRSZ, HASH/GNU, NULL
    let total_len = dynamic + dyn_entries * 16;
    let mut out = vec![0u8; total_len];

    // Ehdr: ELF64 LE, ET_DYN-ish; only phoff/phnum matter for the scanner.
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2;
    out[5] = 1;
    out[32..40].copy_from_slice(&(phoff as u64).to_le_bytes());
    out[54..56].copy_from_slice(&56u16.to_le_bytes());
    out[56..58].copy_from_slice(&2u16.to_le_bytes());

    // Phdr 0: PT_LOAD covering the whole file (vaddr == offset).
    out[phoff..phoff + 4].copy_from_slice(&1u32.to_le_bytes());
    out[phoff + 8..phoff + 16].copy_from_slice(&0u64.to_le_bytes()); // offset
    out[phoff + 16..phoff + 24].copy_from_slice(&0u64.to_le_bytes()); // vaddr
    out[phoff + 32..phoff + 40].copy_from_slice(&(total_len as u64).to_le_bytes()); // filesz
    // Phdr 1: PT_DYNAMIC.
    let pd = phoff + 56;
    out[pd..pd + 4].copy_from_slice(&2u32.to_le_bytes());
    out[pd + 8..pd + 16].copy_from_slice(&(dynamic as u64).to_le_bytes());
    out[pd + 16..pd + 24].copy_from_slice(&(dynamic as u64).to_le_bytes());
    out[pd + 32..pd + 40].copy_from_slice(&(dyn_entries as u64 * 16).to_le_bytes());

    // Dynsym: null symbol + UND entries (shndx 0).
    for (k, name_off) in offs.iter().enumerate() {
        let base = symtab + (k + 1) * 24;
        out[base..base + 4].copy_from_slice(&(*name_off as u32).to_le_bytes());
        out[base + 4] = 0x12; // STB_GLOBAL | STT_FUNC
        // st_shndx stays 0 = UND.
    }

    // Hash table. Both forms count `sym_count` symbols.
    if gnu_hash {
        out[hash..hash + 4].copy_from_slice(&1u32.to_le_bytes()); // nbuckets
        out[hash + 4..hash + 8].copy_from_slice(&1u32.to_le_bytes()); // symoffset
        out[hash + 8..hash + 12].copy_from_slice(&1u32.to_le_bytes()); // bloom_size
        out[hash + 12..hash + 16].copy_from_slice(&0u32.to_le_bytes()); // bloom_shift
        // bloom word (zero), bucket[0] = 1 (points at sym #1).
        out[hash + 16 + 8..hash + 16 + 12].copy_from_slice(&1u32.to_le_bytes());
        // chains[] starts at hash+28; chain for sym #1 (idx 0) with the
        // end-of-chain bit set.
        out[hash + 28..hash + 32].copy_from_slice(&1u32.to_le_bytes());
        let dh = dynamic;
        out[dh..dh + 8].copy_from_slice(&6u64.to_le_bytes()); // DT_SYMTAB
        out[dh + 8..dh + 16].copy_from_slice(&(symtab as u64).to_le_bytes());
        out[dh + 16..dh + 24].copy_from_slice(&5u64.to_le_bytes()); // DT_STRTAB
        out[dh + 24..dh + 32].copy_from_slice(&(strtab as u64).to_le_bytes());
        out[dh + 32..dh + 40].copy_from_slice(&10u64.to_le_bytes()); // DT_STRSZ
        out[dh + 40..dh + 48].copy_from_slice(&(blob.len() as u64).to_le_bytes());
        out[dh + 48..dh + 56].copy_from_slice(&0x6FFF_FEF5u64.to_le_bytes());
        out[dh + 56..dh + 64].copy_from_slice(&(hash as u64).to_le_bytes());
    } else {
        out[hash..hash + 4].copy_from_slice(&1u32.to_le_bytes()); // nbuckets
        out[hash + 4..hash + 8].copy_from_slice(&(sym_count as u32).to_le_bytes()); // nchain
        out[hash + 8..hash + 12].copy_from_slice(&1u32.to_le_bytes()); // bucket[0] = 1
        // chains: last one carries the end bit (content is not walked for
        // DT_HASH counting, but keep it plausible).
        let last_chain = hash + 12 + (sym_count - 1) * 4;
        out[last_chain..last_chain + 4].copy_from_slice(&1u32.to_le_bytes());
        let dh = dynamic;
        out[dh..dh + 8].copy_from_slice(&6u64.to_le_bytes());
        out[dh + 8..dh + 16].copy_from_slice(&(symtab as u64).to_le_bytes());
        out[dh + 16..dh + 24].copy_from_slice(&5u64.to_le_bytes());
        out[dh + 24..dh + 32].copy_from_slice(&(strtab as u64).to_le_bytes());
        out[dh + 32..dh + 40].copy_from_slice(&10u64.to_le_bytes());
        out[dh + 40..dh + 48].copy_from_slice(&(blob.len() as u64).to_le_bytes());
        out[dh + 48..dh + 56].copy_from_slice(&4u64.to_le_bytes()); // DT_HASH
        out[dh + 56..dh + 64].copy_from_slice(&(hash as u64).to_le_bytes());
    }

    // Dynstr blob.
    out[strtab..strtab + blob.len()].copy_from_slice(&blob);
    out
}

#[test]
fn template_guard_rejects_a_glue_und_import_dt_hash() {
    // The wave-2 boot-crash shape: a template cdylib importing a glue
    // symbol no system library exports. The export must refuse instead of
    // shipping an APK the device kills at dlopen.
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_und_hash(&["libc.so", "sola_android_set_immersive"]),
    )
    .unwrap();
    let err = require_system_only_needed(&so).unwrap_err();
    let msg = format!("{err}");
    assert!(msg.contains("sola_android_set_immersive"), "got: {msg}");
    assert!(msg.contains("dlopen"), "got: {msg}");
}

#[test]
fn template_guard_rejects_a_glue_und_import_gnu_hash() {
    // Same refusal through the DT_GNU_HASH path (NDK r27d ships no DT_HASH).
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_und_gnu_hash(&["sola_android_set_immersive"]),
    )
    .unwrap();
    let err = require_system_only_needed(&so).unwrap_err();
    assert!(
        format!("{err}").contains("sola_android_set_immersive"),
        "got: {err}"
    );
}

#[test]
fn template_guard_allows_bionic_und_imports() {
    // Ordinary bionic imports (liblog/libandroid symbols) must sail through:
    // every real cdylib carries dozens of them.
    let dir = tempdir().unwrap();
    let so = dir.path().join("libusagi.so");
    std::fs::write(
        &so,
        build_minimal_elf64_with_und_hash(&[
            "__android_log_write",
            "AAssetManager_open",
            "eglMakeCurrent",
        ]),
    )
    .unwrap();
    require_system_only_needed(&so).expect("bionic UND imports are fine");
}
