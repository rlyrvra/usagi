//! cli/templates/tests.rs (v2.1)
//!
//! Extract/locate per target, URL shaping, cache cold/warm/forced paths, and
//! the SHA-256 sidecar contract. 26 tests; the six harness helpers live here.
//!
//! `canned_server` / `one_shot_server` bind real loopback TCP listeners, so the
//! gate needs 127.0.0.1 available.
//!
//! `host_matches_export_target` matches macOS on any arch: the release ships a
//! universal binary, so `Target::host()` returns `Some(Macos)` on Intel too.
use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use tempfile::tempdir;

/// Spins up an HTTP/1.1 server on 127.0.0.1 that handles each
/// request with the next response in `responses`. Returns the
/// `http://...` base URL.
fn canned_server(responses: Vec<(&'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for resp in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let header = format!(
                "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp.0,
                resp.1.len(),
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&resp.1);
        }
    });
    format!("http://127.0.0.1:{port}/")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Spins up a one-shot HTTP/1.1 server on 127.0.0.1, accepts a single
/// connection, returns the canned response, then exits. Returns the
/// `http://...` URL the caller should hit.
fn one_shot_server(status_line: &'static str, body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buf = [0u8; 4096];
        // Drain the request preamble; not parsed.
        let _ = stream.read(&mut buf);
        let header = format!(
            "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len(),
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
        // Graceful close: half-close our write side, then read until
        // the client closes. Without this, dropping the stream while
        // the client is still draining the body triggers an abortive
        // close on Windows (WSAECONNRESET / os error 10054) and the
        // download surfaces "connection forcibly closed" mid-stream.
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = stream.read(&mut buf);
    });
    format!("http://127.0.0.1:{port}/")
}

/// Build a tar.gz in-memory from `(name, contents)` pairs.
fn make_tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let buf = Vec::new();
    let gz = flate2::write::GzEncoder::new(buf, flate2::Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (name, contents) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, name, *contents).unwrap();
    }
    let gz = tar.into_inner().unwrap();
    gz.finish().unwrap()
}

fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let cursor = std::io::Cursor::new(&mut buf);
        let mut z = zip::ZipWriter::new(cursor);
        let opts: zip::write::SimpleFileOptions =
            zip::write::SimpleFileOptions::default().unix_permissions(0o755);
        for (name, contents) in files {
            z.start_file(*name, opts).unwrap();
            z.write_all(contents).unwrap();
        }
        z.finish().unwrap();
    }
    buf
}

fn write_archive(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

#[test]
fn extracts_linux_tarball_and_locates_usagi() {
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "usagi-x-linux.tar.gz",
        &make_tar_gz(&[("usagi", b"#!/bin/sh\nexit 0\n")]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let rt = locate(extract_dir.path(), Target::Linux).unwrap();
    match rt {
        Runtime::Native { exe } => {
            assert!(exe.is_file());
            assert_eq!(exe.file_name().unwrap(), "usagi");
        }
        _ => panic!("expected Native runtime"),
    }
}

#[test]
fn extracts_macos_tarball_with_same_layout_as_linux() {
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "usagi-x-macos.tar.gz",
        &make_tar_gz(&[("usagi", b"\xCF\xFA\xED\xFEmacho-stub")]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let rt = locate(extract_dir.path(), Target::Macos).unwrap();
    match rt {
        Runtime::Native { exe } => assert!(exe.is_file()),
        _ => panic!("expected Native runtime"),
    }
}

#[test]
fn extracts_windows_zip_and_locates_usagi_exe() {
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "usagi-x-windows.zip",
        &make_zip(&[("usagi.exe", b"MZpe-stub")]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let rt = locate(extract_dir.path(), Target::Windows).unwrap();
    match rt {
        Runtime::Native { exe } => {
            assert!(exe.is_file());
            assert_eq!(exe.file_name().unwrap(), "usagi.exe");
        }
        _ => panic!("expected Native runtime"),
    }
}

#[test]
fn extracts_wasm_tarball_and_locates_all_three_files() {
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "usagi-x-wasm.tar.gz",
        &make_tar_gz(&[
            ("usagi.js", b"// js"),
            ("usagi.wasm", b"\x00asm"),
            ("shell.html", b"<!doctype html>"),
        ]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let rt = locate(extract_dir.path(), Target::Wasm).unwrap();
    match rt {
        Runtime::Web { js, wasm, html } => {
            assert!(js.is_file());
            assert!(wasm.is_file());
            assert!(html.is_file());
        }
        _ => panic!("expected Web runtime"),
    }
}

#[test]
fn locate_finds_nested_runtime_files() {
    // Some archivers (7-zip with absolute paths, in particular) preserve
    // a directory prefix. The locator must walk to find the file.
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "nested.tar.gz",
        &make_tar_gz(&[("target/release/usagi", b"stub")]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let rt = locate(extract_dir.path(), Target::Linux).unwrap();
    match rt {
        Runtime::Native { exe } => {
            // Found nested at target/release/usagi.
            assert!(exe.is_file());
            assert!(exe.ends_with("target/release/usagi"));
        }
        _ => panic!("expected Native runtime"),
    }
}

#[test]
fn locate_errors_when_runtime_missing() {
    let archive_dir = tempdir().unwrap();
    let archive = write_archive(
        archive_dir.path(),
        "empty.tar.gz",
        &make_tar_gz(&[("README", b"unrelated")]),
    );
    let extract_dir = tempdir().unwrap();
    extract(&archive, extract_dir.path()).unwrap();
    let err = locate(extract_dir.path(), Target::Linux).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("usagi"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn detect_rejects_unknown_extension() {
    let dir = tempdir().unwrap();
    let bogus = dir.path().join("template.7z");
    std::fs::write(&bogus, b"").unwrap();
    let dest = tempdir().unwrap();
    let err = extract(&bogus, dest.path()).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("unsupported"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn download_writes_response_body_to_dest() {
    let payload = make_tar_gz(&[("usagi", b"stub")]);
    let url = one_shot_server("200 OK", payload.clone());
    let dir = tempdir().unwrap();
    let dest = dir.path().join("template.tar.gz");
    download(&url, &dest).unwrap();
    let got = std::fs::read(&dest).unwrap();
    assert_eq!(got, payload);
}

#[test]
fn download_then_extract_then_locate_round_trip() {
    let payload = make_tar_gz(&[("usagi", b"stub")]);
    let url = one_shot_server("200 OK", payload);
    let dir = tempdir().unwrap();
    let archive = dir.path().join("template.tar.gz");
    download(&url, &archive).unwrap();
    let extract_dir = dir.path().join("extracted");
    extract(&archive, &extract_dir).unwrap();
    let rt = locate(&extract_dir, Target::Linux).unwrap();
    assert!(matches!(rt, Runtime::Native { .. }));
}

#[test]
fn download_errors_on_404_with_status_and_url() {
    let url = one_shot_server("404 Not Found", b"missing".to_vec());
    let dir = tempdir().unwrap();
    let dest = dir.path().join("template.tar.gz");
    let err = download(&url, &dest).unwrap_err();
    match err {
        Error::Cli(msg) => {
            assert!(msg.contains("404"), "got: {msg}");
            assert!(msg.contains(&url), "got: {msg}");
        }
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn host_matches_export_target() {
    let host = Target::host();
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(host, Some(Target::Linux));
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        assert_eq!(host, Some(Target::LinuxAarch64));
    } else if cfg!(target_os = "macos") {
        assert_eq!(host, Some(Target::Macos));
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        assert_eq!(host, Some(Target::Windows));
    } else {
        assert_eq!(host, None);
    }
}

#[test]
fn template_url_includes_architecture_in_filename() {
    let url = template_url("https://example.com/dl", "0.1.0", Target::Linux, false);
    assert_eq!(
        url,
        "https://example.com/dl/v0.1.0/usagi-0.1.0-linux-x86_64.tar.gz"
    );
}

#[test]
fn template_url_strips_trailing_slash() {
    let url = template_url("https://example.com/dl/", "0.1.0", Target::Windows, false);
    assert_eq!(
        url,
        "https://example.com/dl/v0.1.0/usagi-0.1.0-windows-x86_64.zip"
    );
}

#[test]
fn wasm_template_url_has_no_arch_suffix() {
    let url = template_url("https://example.com", "0.1.0", Target::Wasm, false);
    assert_eq!(url, "https://example.com/v0.1.0/usagi-0.1.0-wasm.tar.gz");
}

#[test]
fn ensure_cached_fetches_extracts_on_cold_cache() {
    let payload = make_tar_gz(&[("usagi", b"stub")]);
    let hash = sha256_hex(&payload);
    let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
    let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar)]);
    let base = base_url.trim_end_matches('/');
    let cache = tempdir().unwrap();
    let dir = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, false, false).unwrap();
    assert!(dir.join("usagi").is_file());
    assert_eq!(dir, cache.path().join("templates/0.1.0/linux"));
}

#[test]
fn ensure_cached_skips_network_on_warm_cache() {
    // Pre-populate cache with a synthetic runtime; point base at a
    // closed port. If ensure_cached tries to fetch, the test fails.
    let cache = tempdir().unwrap();
    let dir = cache.path().join("templates/0.1.0/linux");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("usagi"), b"prefilled").unwrap();
    let dead_base = "http://127.0.0.1:1";
    let got = ensure_cached(
        cache.path(),
        dead_base,
        "0.1.0",
        Target::Linux,
        false,
        false,
    )
    .unwrap();
    assert_eq!(got, dir);
    assert_eq!(std::fs::read(dir.join("usagi")).unwrap(), b"prefilled");
}

#[test]
fn ensure_cached_forces_redownload_when_no_cache() {
    let cache = tempdir().unwrap();
    let dir = cache.path().join("templates/0.1.0/linux");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("usagi"), b"old").unwrap();
    let payload = make_tar_gz(&[("usagi", b"fresh")]);
    let hash = sha256_hex(&payload);
    let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
    let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar)]);
    let base = base_url.trim_end_matches('/');
    let got = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, true, false).unwrap();
    assert_eq!(std::fs::read(got.join("usagi")).unwrap(), b"fresh");
}

#[test]
fn ensure_cached_surfaces_404_with_helpful_hint() {
    let url = one_shot_server("404 Not Found", b"missing".to_vec());
    let base = url.trim_end_matches('/');
    let cache = tempdir().unwrap();
    let err = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, false, false).unwrap_err();
    match err {
        Error::Cli(msg) => {
            assert!(msg.contains("404"), "got: {msg}");
            assert!(msg.contains("--template-path"), "got: {msg}");
        }
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn verify_sha256_matches_expected_hex() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("data");
    std::fs::write(&p, b"hello").unwrap();
    let expected = sha256_hex(b"hello");
    verify_sha256(&p, &expected).unwrap();
}

#[test]
fn verify_sha256_errors_on_mismatch() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("data");
    std::fs::write(&p, b"hello").unwrap();
    let err = verify_sha256(&p, &"0".repeat(64)).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("mismatch"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn parse_sha256_line_accepts_double_space_format() {
    let hex = "a".repeat(64);
    let line = format!("{hex}  some-file.tar.gz\n");
    assert_eq!(parse_sha256_line(&line).unwrap(), hex);
}

#[test]
fn parse_sha256_line_rejects_non_hex() {
    let line = "zzz  bogus";
    assert!(parse_sha256_line(line).is_err());
}

#[test]
fn download_with_verify_passes_when_sidecar_matches() {
    let payload = b"archive-bytes".to_vec();
    let hash = sha256_hex(&payload);
    let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
    let base = canned_server(vec![("200 OK", payload.clone()), ("200 OK", sidecar)]);
    let archive_url = format!("{}{}", base, "archive.tar.gz");
    let dir = tempdir().unwrap();
    let dest = dir.path().join("archive.tar.gz");
    download_with_verify(&archive_url, &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), payload);
}

#[test]
fn download_with_verify_errors_on_hash_mismatch() {
    let payload = b"actual bytes".to_vec();
    let bad_sidecar = format!("{}  archive.tar.gz\n", "0".repeat(64)).into_bytes();
    let base = canned_server(vec![("200 OK", payload), ("200 OK", bad_sidecar)]);
    let archive_url = format!("{}{}", base, "archive.tar.gz");
    let dir = tempdir().unwrap();
    let dest = dir.path().join("archive.tar.gz");
    let err = download_with_verify(&archive_url, &dest).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("mismatch"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn download_with_verify_errors_when_sidecar_missing() {
    let payload = b"archive".to_vec();
    let base = canned_server(vec![("200 OK", payload), ("404 Not Found", b"".to_vec())]);
    let archive_url = format!("{}{}", base, "archive.tar.gz");
    let dir = tempdir().unwrap();
    let dest = dir.path().join("archive.tar.gz");
    let err = download_with_verify(&archive_url, &dest).unwrap_err();
    match err {
        Error::Cli(msg) => assert!(msg.contains("sha256 sidecar"), "got: {msg}"),
        _ => panic!("expected Cli error"),
    }
}

#[test]
fn detect_accepts_tgz_short_form() {
    let dir = tempdir().unwrap();
    let archive = write_archive(
        dir.path(),
        "template.tgz",
        &make_tar_gz(&[("usagi", b"stub")]),
    );
    let dest = tempdir().unwrap();
    extract(&archive, dest.path()).unwrap();
    let rt = locate(dest.path(), Target::Linux).unwrap();
    assert!(matches!(rt, Runtime::Native { .. }));
}

#[test]
fn template_url_appends_luajit_suffix() {
    assert_eq!(
        template_url("https://example.com/dl", "1.5.0", Target::Linux, true),
        "https://example.com/dl/v1.5.0/usagi-1.5.0-linux-x86_64-luajit.tar.gz"
    );
    assert_eq!(
        template_url("https://example.com/dl", "1.5.0", Target::Windows, true),
        "https://example.com/dl/v1.5.0/usagi-1.5.0-windows-x86_64-luajit.zip"
    );
}

/// A warm LuaJIT entry must not satisfy a Lua 5.5 request, or vice versa:
/// shipping the wrong interpreter is silent and fatal for a game.
#[test]
fn luajit_cache_entry_is_distinct_from_lua55() {
    let cache = tempdir().unwrap();
    let root = cache.path().join("templates").join("1.5.0");
    let jit = root.join("linux-luajit");
    let plain = root.join("linux");
    std::fs::create_dir_all(&jit).unwrap();
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(jit.join("usagi"), b"jit").unwrap();
    std::fs::write(plain.join("usagi"), b"plain").unwrap();
    // Closed port: any network attempt fails the test.
    let dead = "http://127.0.0.1:1";
    assert_eq!(
        ensure_cached(cache.path(), dead, "1.5.0", Target::Linux, false, true).unwrap(),
        jit
    );
    assert_eq!(
        ensure_cached(cache.path(), dead, "1.5.0", Target::Linux, false, false).unwrap(),
        plain
    );
}

// ---- v3.2 wave-2 C4: android runtime template -------------------------------

fn make_android_template(version: &str, luajit: bool) -> Vec<(String, Vec<u8>)> {
    let meta = format!("version = \"{version}\"\nluajit = {luajit}\n");
    let so = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    vec![
        ("template.toml".into(), meta.into_bytes()),
        ("lib/arm64-v8a/libusagi.so".into(), so.clone()),
        ("lib/armeabi-v7a/libusagi.so".into(), so.clone()),
        ("lib/x86_64/libusagi.so".into(), so),
        ("framework/android.jar".into(), b"fake jar".to_vec()),
    ]
}

#[test]
fn android_template_meta_parses_version_and_backend() {
    let meta = super::AndroidTemplateMeta::parse("version = \"1.6.1\"\nluajit = true\n").unwrap();
    assert_eq!(meta.version, "1.6.1");
    assert!(meta.luajit);
    let meta = super::AndroidTemplateMeta::parse("version=2.0.0\nluajit = no\n").unwrap();
    assert_eq!(meta.version, "2.0.0");
    assert!(!meta.luajit);
    assert!(super::AndroidTemplateMeta::parse("luajit = true\n").is_err());
}

#[test]
fn android_template_locates_all_three_abis_per_abi_dir() {
    // All three cdylibs share the name libusagi.so; only the per-ABI
    // relative path disambiguates them (a name-based find_file would match
    // the first).
    let dir = tempdir().unwrap();
    let files = make_android_template("1.6.1", false);
    for (name, bytes) in &files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let runtime = locate(dir.path(), Target::Android).unwrap();
    let Runtime::Android {
        libs,
        framework_jar,
        meta,
    } = runtime
    else {
        panic!("expected android runtime");
    };
    assert_eq!(libs.len(), 3);
    assert_eq!(libs[0].0, "arm64-v8a");
    assert!(libs[0].1.ends_with("lib/arm64-v8a/libusagi.so"));
    assert_eq!(libs[1].0, "armeabi-v7a");
    assert_eq!(libs[2].0, "x86_64");
    assert_eq!(
        framework_jar.as_ref().unwrap().file_name().unwrap(),
        "android.jar"
    );
    assert_eq!(meta.version, "1.6.1");
    assert!(!meta.luajit);
}

#[test]
fn android_template_archive_round_trips_through_extract() {
    let dir = tempdir().unwrap();
    let files = make_android_template("1.6.1", false);
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let tar = make_tar_gz(&refs);
    let archive = write_archive(dir.path(), "usagi-1.6.1-android.tar.gz", &tar);
    let out = dir.path().join("tpl");
    std::fs::create_dir_all(&out).unwrap();
    extract(&archive, &out).unwrap();
    let runtime = locate(&out, Target::Android).unwrap();
    let Runtime::Android { libs, .. } = runtime else {
        panic!("expected android runtime");
    };
    assert_eq!(libs.len(), 3);
}

#[test]
fn android_template_missing_an_abi_is_a_hard_error() {
    let dir = tempdir().unwrap();
    let files = make_android_template("1.6.1", false);
    for (name, bytes) in files
        .iter()
        .filter(|(n, _)| n.as_str() != "lib/armeabi-v7a/libusagi.so")
    {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    assert!(locate(dir.path(), Target::Android).is_err());
}
