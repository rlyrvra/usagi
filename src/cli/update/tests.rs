//! cli/update/tests.rs (v2.0)
//!
//! Tag parsing, the version validator, backup naming, and every managed-path
//! refusal plus the Windows verbatim/device carve-outs. 14 tests, moved
//! verbatim from the inline module.
use super::*;

#[test]
fn parses_tag_name_strips_v_prefix() {
    let json = r#"{"tag_name": "v0.5.0", "name": "v0.5.0"}"#;
    assert_eq!(parse_tag_name(json).unwrap(), "0.5.0");
}

#[test]
fn parses_tag_name_without_v_prefix() {
    let json = r#"{"tag_name": "0.5.0"}"#;
    assert_eq!(parse_tag_name(json).unwrap(), "0.5.0");
}

#[test]
fn errors_when_tag_name_missing() {
    let json = r#"{"name": "v0.5.0"}"#;
    let err = parse_tag_name(json).unwrap_err();
    assert!(format!("{err}").contains("tag_name"));
}

#[test]
fn errors_on_invalid_json() {
    let err = parse_tag_name("not json").unwrap_err();
    assert!(format!("{err}").contains("parsing GitHub release JSON"));
}

#[test]
fn version_validator_accepts_release_and_prerelease() {
    assert!(is_valid_version("0.7.0"));
    assert!(is_valid_version("12.34.56"));
    assert!(is_valid_version("1.0.0-rc.1"));
    assert!(is_valid_version("0.7.0-dev"));
}

#[test]
fn version_validator_rejects_garbage() {
    assert!(!is_valid_version("nightly"));
    assert!(!is_valid_version("v0.7.0"));
    assert!(!is_valid_version("0.7"));
    assert!(!is_valid_version("0.7.0.1"));
    assert!(!is_valid_version("0.a.0"));
    assert!(!is_valid_version(""));
    assert!(!is_valid_version("../../etc/passwd"));
}

#[test]
fn backup_path_appends_bak_without_replacing_extension() {
    assert_eq!(
        backup_path(Path::new("/usr/local/bin/usagi")),
        PathBuf::from("/usr/local/bin/usagi.bak")
    );
    assert_eq!(
        backup_path(Path::new(r"C:\Tools\usagi.exe")),
        PathBuf::from(r"C:\Tools\usagi.exe.bak")
    );
}

#[test]
fn refuses_cargo_install_path() {
    let p = PathBuf::from("/home/alice/.cargo/bin/usagi");
    let err = refuse_managed_install(&p).unwrap_err();
    assert!(format!("{err}").contains(".cargo/bin"));
}

#[test]
fn refuses_cargo_target_release_build() {
    let p = PathBuf::from("/home/alice/code/usagi/target/release/usagi");
    let err = refuse_managed_install(&p).unwrap_err();
    assert!(format!("{err}").contains("target/release"));
}

#[test]
fn refuses_homebrew_path() {
    let p = PathBuf::from("/opt/homebrew/bin/usagi");
    assert!(refuse_managed_install(&p).is_err());
}

#[test]
fn refuses_nix_store_path() {
    let p = PathBuf::from("/nix/store/abc-usagi/bin/usagi");
    assert!(refuse_managed_install(&p).is_err());
}

#[test]
fn refuses_unc_path() {
    // Path::to_string_lossy on Windows preserves backslashes; we
    // normalize them to '/' so the UNC check is portable.
    let p = PathBuf::from(r"\\server\share\usagi.exe");
    let err = refuse_managed_install(&p).unwrap_err();
    assert!(format!("{err}").contains("network paths"));
}

#[test]
fn allows_normal_user_install() {
    assert!(refuse_managed_install(Path::new("/usr/local/bin/usagi")).is_ok());
    assert!(refuse_managed_install(Path::new("/home/alice/bin/usagi")).is_ok());
    assert!(refuse_managed_install(Path::new(r"C:\Tools\usagi.exe")).is_ok());
}

#[test]
fn allows_windows_verbatim_local_path() {
    // `std::fs::canonicalize` on Windows returns these for normal
    // installs; they must not be rejected as UNC.
    assert!(refuse_managed_install(Path::new(r"\\?\C:\Tools\usagi.exe")).is_ok());
    assert!(refuse_managed_install(Path::new(r"\\.\C:\Tools\usagi.exe")).is_ok());
}
