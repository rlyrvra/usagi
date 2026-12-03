//! core/version.rs (v1.0)
//!
//! Two renderings of one version. `VERSION` is bare semver and keys release
//! artifact filenames, template URLs, and the `usagi update` tag comparison.
//! `DISPLAY` carries the fork suffix for humans.
//!
//! The suffix deliberately stays out of `Cargo.toml`: a hyphen there marks the
//! build pre-release, and `cli::update` refuses to update pre-release builds.
//! Keeping `VERSION` clean is what lets a tagged fork release self-update.

/// Bare package version. Never append the fork suffix here — the release
/// workflow names archives from the git tag, which carries no suffix.
#[cfg_attr(any(target_os = "emscripten", target_os = "android"), allow(dead_code))]
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Human-facing version, e.g. `1.5.0-zeafy`. Used by `--version`, the boot
/// log, and the `usagi init` / `usagi refresh` file stamps.
pub const DISPLAY: &str = concat!(env!("CARGO_PKG_VERSION"), "-zeafy");

