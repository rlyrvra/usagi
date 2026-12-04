//! cli/templates.rs (v3.2)
//!
//! Runtime templates for `usagi export`: fetch or read a release archive,
//! verify it, extract it, locate the runtime files inside.
//!
//! Archive layouts, from `.github/workflows/release.yml`:
//! - linux / linux-aarch64 / macos: tar.gz with `usagi` at root
//! - windows: zip with `usagi.exe`
//! - wasm: tar.gz with `usagi.js`, `usagi.wasm`, `shell.html`
//! - android (v3.2, wave-2 C4): tar.gz with `lib/<abi>/libusagi.so` for
//!   arm64-v8a / armeabi-v7a / x86_64, `framework/android.jar` (the
//!   manifest-compiler resource table), and a `template.toml` carrying the
//!   engine version + Lua backend the runtime was built with. The cdylibs
//!   are game-independent (the game rides in `assets/game.usagi`), so the
//!   export needs no NDK and no engine checkout when a matching template
//!   is published.
//!
//! Invariants:
//! - Network fetches require a matching `<url>.sha256` sidecar. A mismatch or a
//!   missing sidecar is a hard error. `--template-path` skips verification
//!   because the user supplied the archive directly.
//! - Downloads are size-capped so a misconfigured `USAGI_TEMPLATE_BASE` or a
//!   hostile mirror cannot stream unbounded bytes to disk.
//! - `locate` walks the extracted tree, so archives may be flat or nested.
//! - A cache entry only counts as warm when `locate` succeeds on it; the key is
//!   `(version, target)`.
//! - `Target::host()` short-circuits the fetch entirely: a host-target export
//!   fuses the running binary and never touches the network.

use crate::{Error, Result};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Filename and cache-key suffix for the LuaJIT runtime. Lua 5.5 keeps the
/// unsuffixed name so existing warm caches stay valid.
fn backend_suffix(luajit: bool) -> &'static str {
    if luajit { "-luajit" } else { "" }
}

/// Names match the suffix in release artifacts (`usagi-<ver>-<target>.<ext>`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Linux,
    LinuxAarch64,
    Macos,
    Windows,
    Wasm,
    /// The prebuilt Android runtime (wave-2 C4): three cdylibs + the
    /// framework jar. Not part of `Target::ALL` — `export_all` drives the
    /// android leg separately (template mode only) so a missing template
    /// degrades to a per-target warning instead of a second loop.
    Android,
}

impl Target {
    pub const ALL: [Target; 5] = [
        Target::Linux,
        Target::LinuxAarch64,
        Target::Macos,
        Target::Windows,
        Target::Wasm,
    ];

    /// Short user-facing name: `--target` values, zip basenames, cache key.
    pub fn as_str(self) -> &'static str {
        match self {
            Target::Linux => "linux",
            Target::LinuxAarch64 => "linux-aarch64",
            Target::Macos => "macos",
            Target::Windows => "windows",
            // Distribution says "web"; filenames keep "wasm" (platform_str).
            Target::Wasm => "web",
            Target::Android => "android",
        }
    }

    /// Platform string in release filenames and the auto-fetch URL
    /// (`usagi-<ver>-<platform>.<ext>`). Carries the arch so multi-arch builds
    /// of one OS stay distinct.
    pub fn platform_str(self) -> &'static str {
        match self {
            Target::Linux => "linux-x86_64",
            Target::LinuxAarch64 => "linux-aarch64",
            // Universal (arm64 + x86_64), so no arch suffix. The release also
            // publishes a `macos-aarch64` alias so pre-universal (<= v1.1.x)
            // arm-Mac builds running `usagi update` still resolve.
            Target::Macos => "macos",
            Target::Windows => "windows-x86_64",
            Target::Wasm => "wasm",
            Target::Android => "android",
        }
    }

    pub fn archive_ext(self) -> &'static str {
        match self {
            Target::Windows => "zip",
            _ => "tar.gz",
        }
    }

    /// True for the prebuilt Android runtime; the android export path reads
    /// `Runtime::Android` and needs no host executable.
    pub fn is_android(self) -> bool {
        matches!(self, Target::Android)
    }

    /// The target matching the running binary, if it ships as a release
    /// template. Lets a host-target export fuse the running exe with no
    /// network. macOS matches on either arch (universal binary).
    pub fn host() -> Option<Target> {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Target::Linux)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Some(Target::LinuxAarch64)
        } else if cfg!(target_os = "macos") {
            // Universal macOS binary covers both arm64 and x86_64, so the
            // Intel host resolves to the same template as Apple Silicon.
            Some(Target::Macos)
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Target::Windows)
        } else {
            None
        }
    }
}

/// GitHub Releases page for the canonical project. Override at runtime
/// with `USAGI_TEMPLATE_BASE` for forks, mirrors, or air-gapped registries.
pub const DEFAULT_TEMPLATE_BASE: &str = "https://github.com/rlyrvra/usagi/releases/download";

pub fn template_base() -> String {
    std::env::var("USAGI_TEMPLATE_BASE").unwrap_or_else(|_| DEFAULT_TEMPLATE_BASE.to_string())
}

pub fn template_url(base_url: &str, version: &str, target: Target, luajit: bool) -> String {
    let base = base_url.trim_end_matches('/');
    format!(
        "{base}/v{version}/usagi-{version}-{}{}.{}",
        target.platform_str(),
        backend_suffix(luajit),
        target.archive_ext()
    )
}

/// Per-OS cache root: XDG cache on linux, `~/Library/Caches` on macOS,
/// `%LOCALAPPDATA%` on windows.
pub fn cache_dir() -> Result<PathBuf> {
    directories::ProjectDirs::from("com", "usagiengine", "usagi")
        .map(|d| d.cache_dir().to_path_buf())
        .ok_or_else(|| Error::Cli("could not resolve OS cache directory".into()))
}

/// Root of cached template extractions: `<cache_dir()>/templates/`.
pub fn cache_templates_root() -> Result<PathBuf> {
    Ok(cache_dir()?.join("templates"))
}

/// `usagi templates list`: prints `<version> <target> <bytes>` per entry.
pub fn list_cache(root: &Path) -> Result<()> {
    if !root.exists() {
        crate::msg::info!("no templates cached at {}", root.display());
        return Ok(());
    }
    let mut total: u64 = 0;
    let mut count = 0;
    for ver_entry in read_subdirs(root)? {
        let version = ver_entry.file_name();
        for tgt_entry in read_subdirs(&ver_entry.path())? {
            let target = tgt_entry.file_name();
            let bytes = dir_size(&tgt_entry.path())?;
            total += bytes;
            count += 1;
            println!(
                "{:<20} {:<10} {:>10} bytes",
                version.to_string_lossy(),
                target.to_string_lossy(),
                bytes,
            );
        }
    }
    crate::msg::info!("{count} cached, {total} bytes total at {}", root.display());
    Ok(())
}

/// Wipes every cached template at `root`. Used by `usagi templates clear`.
pub fn clear_cache(root: &Path) -> Result<()> {
    if !root.exists() {
        crate::msg::info!("nothing to clear at {}", root.display());
        return Ok(());
    }
    std::fs::remove_dir_all(root)
        .map_err(|e| Error::Cli(format!("clearing {}: {e}", root.display())))?;
    crate::msg::info!("cleared {}", root.display());
    Ok(())
}

fn read_subdirs(dir: &Path) -> Result<Vec<std::fs::DirEntry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        if entry.path().is_dir() {
            out.push(entry);
        }
    }
    out.sort_by_key(|e| e.file_name());
    Ok(out)
}

fn dir_size(dir: &Path) -> Result<u64> {
    let mut total = 0;
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        let path = entry.path();
        if path.is_dir() {
            total += dir_size(&path)?;
        } else {
            total += std::fs::metadata(&path)
                .map(|m| m.len())
                .map_err(|e| Error::Cli(format!("stat {}: {e}", path.display())))?;
        }
    }
    Ok(total)
}

/// Returns a cached, extracted template directory for `(version, target)`,
/// downloading + extracting if needed. `no_cache` forces a re-download.
pub fn ensure_cached(
    cache_root: &Path,
    base_url: &str,
    version: &str,
    target: Target,
    no_cache: bool,
    luajit: bool,
) -> Result<PathBuf> {
    let dir = cache_root.join("templates").join(version).join(format!(
        "{}{}",
        target.as_str(),
        backend_suffix(luajit)
    ));
    if !no_cache && dir.exists() && locate(&dir, target).is_ok() {
        return Ok(dir);
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| Error::Cli(format!("clearing stale cache {}: {e}", dir.display())))?;
    }
    let scratch =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating download tmpdir: {e}")))?;
    let archive = scratch.path().join(format!(
        "usagi-{version}-{}{}.{}",
        target.platform_str(),
        backend_suffix(luajit),
        target.archive_ext()
    ));
    let url = template_url(base_url, version, target, luajit);
    crate::msg::info!("downloading {url}");
    download_with_verify(&url, &archive).map_err(|e| match e {
        Error::Cli(msg) => Error::Cli(format!(
            "{msg}. If this version isn't published, pass --template-path or --template-url."
        )),
        other => other,
    })?;
    extract(&archive, &dir)?;
    Ok(dir)
}

#[derive(Debug)]
pub enum Runtime {
    /// Native target: one executable to fuse a bundle onto.
    Native { exe: PathBuf },
    /// Web target: separate runtime files written next to the bundle.
    Web {
        js: PathBuf,
        wasm: PathBuf,
        html: PathBuf,
    },
    /// Android target (v3.2, C4): one cdylib per ABI directory (the dir
    /// names are the APK `lib/<abi>` names), the optional framework jar
    /// bundled for NDK-free manifest compilation, and the template's
    /// metadata (version + backend) for the export-time match check.
    Android {
        libs: Vec<(&'static str, PathBuf)>,
        framework_jar: Option<PathBuf>,
        meta: AndroidTemplateMeta,
    },
}

/// `template.toml` from the android runtime template. The export refuses a
/// mismatch so a stale cache can never fuse a game against a runtime built
/// from a different engine version or Lua backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndroidTemplateMeta {
    pub version: String,
    pub luajit: bool,
}

impl AndroidTemplateMeta {
    /// Parses the tiny key = value file; unknown keys are ignored so the
    /// format can grow without breaking older exporters.
    pub fn parse(text: &str) -> Result<Self> {
        let mut version = None;
        let mut luajit = false;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "version" => version = Some(v.trim().trim_matches('"').to_owned()),
                "luajit" => luajit = matches!(v.trim(), "true" | "1" | "yes"),
                _ => {}
            }
        }
        Ok(Self {
            version: version.ok_or_else(|| {
                Error::Cli("android template.toml is missing the 'version' key".into())
            })?,
            luajit,
        })
    }
}

/// Ceiling on one archive download. Real binaries are a few MB.
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Streams `url` to `dest`. ureq's default `http_status_as_error` means
/// 4xx/5xx surface as `call()` errors with the status in the message.
pub fn download(url: &str, dest: &Path) -> Result<()> {
    let mut response = ureq::get(url)
        .call()
        .map_err(|e| Error::Cli(format!("downloading {url}: {e}")))?;
    let mut out =
        File::create(dest).map_err(|e| Error::Cli(format!("creating {}: {e}", dest.display())))?;
    let mut body = response.body_mut().as_reader().take(MAX_ARCHIVE_BYTES + 1);
    let written = std::io::copy(&mut body, &mut out)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", dest.display())))?;
    if written > MAX_ARCHIVE_BYTES {
        return Err(Error::Cli(format!(
            "response from {url} exceeds {MAX_ARCHIVE_BYTES}-byte cap"
        )));
    }
    Ok(())
}

/// Downloads, then verifies against the published `<archive_url>.sha256`
/// sidecar. Used by auto-fetch and `--template-url`; `--template-path` skips
/// verification because the user supplied the archive.
pub fn download_with_verify(archive_url: &str, dest: &Path) -> Result<()> {
    download(archive_url, dest)?;
    let sidecar_url = format!("{archive_url}.sha256");
    let sidecar_text = fetch_text(&sidecar_url).map_err(|e| match e {
        Error::Cli(msg) => Error::Cli(format!("fetching sha256 sidecar: {msg}")),
        other => other,
    })?;
    let expected = parse_sha256_line(&sidecar_text)?;
    verify_sha256(dest, &expected)
}

fn fetch_text(url: &str) -> Result<String> {
    const MAX_TEXT_BYTES: u64 = 64 * 1024;
    let mut response = ureq::get(url)
        .call()
        .map_err(|e| Error::Cli(format!("downloading {url}: {e}")))?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_TEXT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Cli(format!("reading body of {url}: {e}")))?;
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(Error::Cli(format!(
            "response from {url} exceeds {MAX_TEXT_BYTES}-byte cap"
        )));
    }
    String::from_utf8(bytes).map_err(|e| Error::Cli(format!("non-utf8 body from {url}: {e}")))
}

/// Parses a `sha256sum`-style sidecar (`<hex>  <filename>`). Tolerates
/// single- or double-space separators and leading whitespace.
pub fn parse_sha256_line(text: &str) -> Result<String> {
    let token = text
        .split_whitespace()
        .next()
        .ok_or_else(|| Error::Cli("empty sha256 sidecar".into()))?;
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Cli(format!("malformed sha256 in sidecar: {token}")));
    }
    Ok(token.to_ascii_lowercase())
}

/// Streams `path` through SHA-256 and compares to `expected_hex`
/// (case-insensitive). Errors loudly on mismatch.
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path)
        .map_err(|e| Error::Cli(format!("opening {} for verify: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| Error::Cli(format!("reading {} for verify: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected_hex.to_ascii_lowercase() {
        return Err(Error::Cli(format!(
            "sha256 mismatch for {}: expected {expected_hex}, got {actual}",
            path.display()
        )));
    }
    Ok(())
}

/// Auto-detects tar.gz vs zip from the file extension.
pub fn extract(archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)
        .map_err(|e| Error::Cli(format!("create extraction dir {}: {e}", dest.display())))?;
    match ArchiveKind::detect(archive)? {
        ArchiveKind::TarGz => extract_tar_gz(archive, dest),
        ArchiveKind::Zip => extract_zip(archive, dest),
    }
}

/// Walks the extracted tree so the archive's layout can be flat or nested.
pub fn locate(dir: &Path, target: Target) -> Result<Runtime> {
    match target {
        Target::Linux | Target::LinuxAarch64 | Target::Macos => Ok(Runtime::Native {
            exe: find_file(dir, "usagi")?,
        }),
        Target::Windows => Ok(Runtime::Native {
            exe: find_file(dir, "usagi.exe")?,
        }),
        Target::Wasm => {
            let js = find_file(dir, "usagi.js")?;
            let wasm = find_file(dir, "usagi.wasm")?;
            // Fall back to the source tree's shell.html for templates
            // built before release.yml started bundling it.
            let html = find_file(dir, "shell.html")
                .ok()
                .or_else(|| Some(PathBuf::from("web/shell.html")).filter(|p| p.is_file()))
                .ok_or_else(|| {
                    Error::Cli(
                        "shell.html missing from wasm template and no fallback at web/shell.html"
                            .into(),
                    )
                })?;
            Ok(Runtime::Web { js, wasm, html })
        }
        Target::Android => {
            // Exact relative paths: all three ABIs ship a file named
            // `libusagi.so`, so a name-based search would match the first.
            const ABIS: [&str; 3] = ["arm64-v8a", "armeabi-v7a", "x86_64"];
            let mut libs = Vec::new();
            for abi in ABIS {
                let rel = format!("lib/{abi}/libusagi.so");
                libs.push((abi, find_relative(dir, &rel)?));
            }
            let framework_jar = find_relative(dir, "framework/android.jar").ok();
            let meta_path = find_relative(dir, "template.toml")?;
            let meta = AndroidTemplateMeta::parse(
                &std::fs::read_to_string(&meta_path)
                    .map_err(|e| Error::Cli(format!("reading {}: {e}", meta_path.display())))?,
            )?;
            Ok(Runtime::Android {
                libs,
                framework_jar,
                meta,
            })
        }
    }
}

enum ArchiveKind {
    TarGz,
    Zip,
}

impl ArchiveKind {
    fn detect(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::Cli(format!("invalid archive path: {}", path.display())))?;
        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Ok(Self::TarGz)
        } else if name.ends_with(".zip") {
            Ok(Self::Zip)
        } else {
            Err(Error::Cli(format!(
                "unsupported archive extension (want .tar.gz, .tgz, or .zip): {}",
                path.display()
            )))
        }
    }
}

fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive)
        .map_err(|e| Error::Cli(format!("opening {}: {e}", archive.display())))?;
    let gz = flate2::read::GzDecoder::new(f);
    let mut tar = tar::Archive::new(gz);
    tar.unpack(dest)
        .map_err(|e| Error::Cli(format!("extracting {}: {e}", archive.display())))?;
    Ok(())
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive)
        .map_err(|e| Error::Cli(format!("opening {}: {e}", archive.display())))?;
    let mut z = zip::ZipArchive::new(f)
        .map_err(|e| Error::Cli(format!("reading zip {}: {e}", archive.display())))?;
    z.extract(dest)
        .map_err(|e| Error::Cli(format!("extracting {}: {e}", archive.display())))?;
    Ok(())
}

/// Recursive search for a file by exact name. Returns the first match.
fn find_file(dir: &Path, name: &str) -> Result<PathBuf> {
    fn walk(dir: &Path, name: &str) -> io::Result<Option<PathBuf>> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            if ft.is_file() && entry.file_name() == name {
                return Ok(Some(entry.path()));
            } else if ft.is_dir()
                && let Some(found) = walk(&entry.path(), name)?
            {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }
    walk(dir, name)
        .map_err(|e| Error::Cli(format!("scanning {} for {name}: {e}", dir.display())))?
        .ok_or_else(|| {
            Error::Cli(format!(
                "{name} not found in extracted template at {}",
                dir.display()
            ))
        })
}

/// Exact relative-path lookup (v3.2): finds `dir/<rel>` anywhere *below*
/// `dir`, so the archive may nest the whole layout one or two levels deep.
/// Unlike `find_file`, this disambiguates same-named files (all three
/// android ABIs ship `libusagi.so`) by their directory position.
fn find_relative(dir: &Path, rel: &str) -> Result<PathBuf> {
    fn walk(dir: &Path, rel: &Path) -> io::Result<Option<PathBuf>> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            if ft.is_dir() {
                if let Some(found) = walk(&entry.path(), rel)? {
                    return Ok(Some(found));
                }
            } else if entry.path().ends_with(rel) {
                return Ok(Some(entry.path()));
            }
        }
        Ok(None)
    }
    let rel = Path::new(rel);
    walk(dir, rel)
        .map_err(|e| Error::Cli(format!("scanning {} for {rel:?}: {e}", dir.display())))?
        .ok_or_else(|| {
            Error::Cli(format!(
                "{rel:?} not found in extracted template at {}",
                dir.display()
            ))
        })
}

#[cfg(test)]
mod tests;
