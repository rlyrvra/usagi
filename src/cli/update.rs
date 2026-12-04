//! cli/update.rs (v3.1)
//!
//! `usagi update`: replaces the running binary with the latest tagged GitHub
//! release. Reuses the templates download + SHA-256 verify + extract pipeline
//! (same archives, same sidecars), then hands the extracted binary to
//! `self_replace` for the platform-specific in-place swap.
//!
//! Invariants:
//! - Refuses managed install paths (cargo target / `.cargo/bin`, Nix store,
//!   Homebrew) and real UNC paths. Windows verbatim (`\\?\`) and device
//!   (`\\.\`) prefixes are local paths and must pass.
//! - A pre-release version (a `-` in `CARGO_PKG_VERSION`) skips the update.
//! - The download stages next to the running exe so the final rename stays on
//!   one filesystem (cross-volume rename is EXDEV), and doubles as a
//!   writability pre-flight before any network call.
//! - The tag is validated before it flows into a URL.
//! - The previous binary is kept as `<exe>.bak` — extension appended, not
//!   replaced — for rollback.

use crate::templates::{self, Runtime, Target};
use crate::{Error, Result, msg};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

const RELEASES_API: &str = "https://api.github.com/repos/rlyrvra/usagi/releases/latest";

/// Cap on the GitHub releases JSON body. The real response is ~16 KB; 1 MiB is
/// headroom that still bounds a misbehaving upstream.
const MAX_API_BYTES: u64 = 1024 * 1024;

pub fn run() -> Result<()> {
    let target = Target::host().ok_or_else(|| {
        Error::Cli(format!(
            "no published binary for this platform ({} / {}). \
             See https://github.com/rlyrvra/usagi/releases",
            std::env::consts::OS,
            std::env::consts::ARCH,
        ))
    })?;
    if matches!(target, Target::Wasm) {
        return Err(Error::Cli(
            "`usagi update` is not supported on the web build".into(),
        ));
    }
    let current = crate::core::version::VERSION;
    if current.contains('-') {
        msg::warn!(
            "running pre-release version v{current}; skipping update. Rebuild from source or check out a release tag."
        );
        return Ok(());
    }
    let current_exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|e| Error::Cli(format!("resolving current_exe: {e}")))?;
    refuse_managed_install(&current_exe)?;
    let parent = current_exe.parent().ok_or_else(|| {
        Error::Cli(format!(
            "current_exe has no parent directory: {}",
            current_exe.display()
        ))
    })?;
    // Stage the download next to the running binary so the final
    // rename stays on the same filesystem (cross-volume rename is
    // EXDEV / os error 17). Doubles as a writability pre-flight: if
    // the parent dir isn't writable, this fails before we touch the
    // network.
    let scratch = tempfile::Builder::new()
        .prefix(".usagi-update-")
        .tempdir_in(parent)
        .map_err(|e| {
            Error::Cli(format!(
                "cannot stage update next to {}: {e}. \
                 The binary's directory must be writable; try with elevated permissions.",
                current_exe.display()
            ))
        })?;
    msg::info!("checking {RELEASES_API}");
    let latest = fetch_latest_version()?;
    if !is_valid_version(&latest) {
        return Err(Error::Cli(format!(
            "unexpected tag {latest:?} from GitHub; expected MAJOR.MINOR.PATCH"
        )));
    }
    if latest == current {
        msg::info!("already on latest: v{current}");
        return Ok(());
    }
    msg::info!("updating v{current} -> v{latest}");
    let luajit = crate::core::lua::backend_name() == "luajit";
    let archive = scratch.path().join(format!(
        "usagi-{latest}-{}{}.{}",
        target.platform_str(),
        if luajit { "-luajit" } else { "" },
        target.archive_ext()
    ));
    let url = templates::template_url(&templates::template_base(), &latest, target, luajit);
    msg::info!("downloading {url}");
    templates::download_with_verify(&url, &archive)?;
    let extract_dir = scratch.path().join("extract");
    templates::extract(&archive, &extract_dir)?;
    let new_exe = match templates::locate(&extract_dir, target)? {
        Runtime::Native { exe } => exe,
        Runtime::Web { .. } => {
            return Err(Error::Cli(
                "expected native binary in update archive, found web runtime".into(),
            ));
        }
        Runtime::Android { .. } => {
            return Err(Error::Cli(
                "expected native binary in update archive, found android runtime".into(),
            ));
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&new_exe)
            .map_err(|e| Error::Cli(format!("stat {}: {e}", new_exe.display())))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&new_exe, perms)
            .map_err(|e| Error::Cli(format!("chmod {}: {e}", new_exe.display())))?;
    }
    let backup = backup_path(&current_exe);
    std::fs::copy(&current_exe, &backup).map_err(|e| {
        Error::Cli(format!(
            "backing up current binary to {}: {e}",
            backup.display()
        ))
    })?;
    self_replace::self_replace(&new_exe)
        .map_err(|e| Error::Cli(format!("replacing current executable: {e}")))?;
    msg::info!(
        "updated to v{latest}; previous binary saved to {}",
        backup.display()
    );
    Ok(())
}

/// Appends `.bak` without replacing the existing extension, so `usagi.exe`
/// becomes `usagi.exe.bak`: not invocable by accident, and a clear rollback.
fn backup_path(exe: &Path) -> PathBuf {
    let mut s = OsString::from(exe);
    s.push(".bak");
    PathBuf::from(s)
}

/// Refuses binaries placed by a package manager, build tree, or shim. We ship
/// to none of these channels, so a hit is almost certainly `usagi update` run
/// against the wrong binary.
fn refuse_managed_install(exe: &Path) -> Result<()> {
    let path = exe.to_string_lossy().replace('\\', "/");
    let blocked: &[&str] = &[
        "/.cargo/bin/",
        "/target/debug/",
        "/target/release/",
        "/nix/store/",
        "/opt/homebrew/",
        "/home/linuxbrew/",
        "/usr/local/Cellar/",
    ];
    if let Some(marker) = blocked.iter().find(|m| path.contains(*m)) {
        return Err(Error::Cli(format!(
            "refusing to update {}: path contains '{marker}'. \
             `usagi update` only replaces binaries downloaded from GitHub releases.",
            exe.display()
        )));
    }
    // Real UNC paths only. `\\?\` (verbatim) and `\\.\` (DOS device)
    // prefixes also start with `//` after separator normalization, but
    // `std::fs::canonicalize` routinely returns `\\?\C:\...` for normal
    // Windows installs — those must be allowed through.
    if path.starts_with("//") && !path.starts_with("//?/") && !path.starts_with("//./") {
        return Err(Error::Cli(format!(
            "refusing to update {}: network paths are not supported.",
            exe.display()
        )));
    }
    Ok(())
}

/// Loosely validates the GitHub tag before it flows into a URL:
/// `MAJOR.MINOR.PATCH` with an optional pre-release tail.
fn is_valid_version(s: &str) -> bool {
    let core = s.split('-').next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn fetch_latest_version() -> Result<String> {
    match ureq::get(RELEASES_API)
        .header("User-Agent", concat!("usagi/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(mut response) => {
            let mut bytes = Vec::new();
            response
                .body_mut()
                .as_reader()
                .take(MAX_API_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| Error::Cli(format!("reading body of {RELEASES_API}: {e}")))?;
            if bytes.len() as u64 > MAX_API_BYTES {
                return Err(Error::Cli(format!(
                    "response from {RELEASES_API} exceeds {MAX_API_BYTES}-byte cap"
                )));
            }
            let text = String::from_utf8(bytes)
                .map_err(|e| Error::Cli(format!("non-utf8 body from {RELEASES_API}: {e}")))?;
            parse_tag_name(&text)
        }
        Err(ureq::Error::StatusCode(403)) => Err(Error::Cli(
            "GitHub API returned 403; likely rate limited (60 req/hour per IP). Try again later."
                .into(),
        )),
        Err(ureq::Error::StatusCode(404)) => Err(Error::Cli(
            "GitHub API returned 404; no published release found.".into(),
        )),
        Err(e) => Err(Error::Cli(format!("fetching {RELEASES_API}: {e}"))),
    }
}

fn parse_tag_name(json: &str) -> Result<String> {
    let v: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| Error::Cli(format!("parsing GitHub release JSON: {e}")))?;
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or_else(|| Error::Cli("GitHub release JSON missing tag_name".into()))?;
    Ok(tag.trim_start_matches('v').to_string())
}

#[cfg(test)]
mod tests;
