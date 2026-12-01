//! cli/macos_app.rs (v3.0)
//!
//! Stages the `.app` layout Finder and Launch Services expect for
//! `usagi export --target macos`:
//!
//! ```text
//! <name>.app/
//!   Contents/
//!     Info.plist
//!     PkgInfo
//!     MacOS/<slug>             (fused exe, +x via bundle::fuse)
//!     Resources/AppIcon.icns   (optional)
//! ```
//!
//! `CFBundleIdentifier` is the caller-resolved `game_id` — the same string
//! save data namespaces on, so saves and the bundle stay in lockstep.
//! Code signing / notarization are out of scope; unsigned apps launch via
//! right-click then Open.

use crate::{Error, Result};
use std::path::{Path, PathBuf};

const APP_ICON_FILE: &str = "AppIcon";

/// Creates the `.app` tree under `stage` and returns `Contents/MacOS/<slug>`
/// for the caller to fuse into (`bundle::fuse` handles the +x chmod).
/// `display` names the `.app` and the Info.plist *Name keys; `slug` names
/// the binary and CFBundleExecutable so `argv[0]` stays shell-friendly.
/// `Some(icns_bytes)` also writes `Resources/AppIcon.icns` and adds
/// `CFBundleIconFile` to the plist.
pub fn stage_app_layout(
    stage: &Path,
    display: &str,
    slug: &str,
    bundle_id: &str,
    icns_bytes: Option<&[u8]>,
) -> Result<PathBuf> {
    let app = stage.join(format!("{display}.app"));
    let contents = app.join("Contents");
    let macos_dir = contents.join("MacOS");
    std::fs::create_dir_all(&macos_dir)
        .map_err(|e| Error::Cli(format!("creating {}: {e}", macos_dir.display())))?;
    if let Some(bytes) = icns_bytes {
        let resources = contents.join("Resources");
        std::fs::create_dir_all(&resources)
            .map_err(|e| Error::Cli(format!("creating {}: {e}", resources.display())))?;
        let icns_path = resources.join(format!("{APP_ICON_FILE}.icns"));
        std::fs::write(&icns_path, bytes)
            .map_err(|e| Error::Cli(format!("writing {}: {e}", icns_path.display())))?;
    }
    std::fs::write(
        contents.join("Info.plist"),
        info_plist_xml(display, slug, bundle_id, icns_bytes.is_some()),
    )
    .map_err(|e| Error::Cli(format!("writing Info.plist: {e}")))?;
    // PkgInfo is the legacy 8-byte type+creator code Launch Services still
    // reads on older paths. "APPL????" is the standard "generic application,
    // no creator" pair. Cheap to write, avoids edge-case recognition bugs
    // on tools that pre-date Info.plist-only bundles.
    std::fs::write(contents.join("PkgInfo"), b"APPL????")
        .map_err(|e| Error::Cli(format!("writing PkgInfo: {e}")))?;
    Ok(macos_dir.join(slug))
}

/// Hand-rolled Info.plist XML carrying the minimum keys Finder / Launch
/// Services / Gatekeeper consult: identity (*Name, Executable, Identifier),
/// APPL package type, required version keys, `LSMinimumSystemVersion`
/// matching the macos-aarch64 release target, and `NSHighResolutionCapable`
/// so Retina backing-store kicks in. `CFBundleIconFile` is added only when
/// an icns was staged.
fn info_plist_xml(display: &str, slug: &str, bundle_id: &str, with_icon: bool) -> String {
    let icon_block = if with_icon {
        format!("    <key>CFBundleIconFile</key>\n    <string>{APP_ICON_FILE}</string>\n")
    } else {
        String::new()
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>{display_escaped}</string>
    <key>CFBundleExecutable</key>
    <string>{slug_escaped}</string>
{icon_block}    <key>CFBundleIdentifier</key>
    <string>{bundle_id_escaped}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>{display_escaped}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>1.0</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.games</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
"#,
        display_escaped = xml_escape(display),
        slug_escaped = xml_escape(slug),
        bundle_id_escaped = xml_escape(bundle_id),
    )
}

/// Escape the five characters that matter inside `<string>` values. Names
/// almost never contain these, but a stray `&` in a project name should
/// not produce a malformed plist that Launch Services silently rejects.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests;
