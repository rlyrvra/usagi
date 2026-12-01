//! core/persistence/settings.rs (v3.0)
//!
//! Per-game settings (music/SFX volume, fullscreen, rotation), persisted
//! beside save data: native `settings.json` in the per-game OS data dir,
//! web localStorage under `usagi.settings.<game_id>` via the shared save
//! shim.
//!
//! Invariants:
//! - Load is best-effort: a missing or malformed blob returns defaults and
//!   logs, never panics. Unknown JSON keys are ignored for forward-compat.
//! - The legacy single `volume` key (Usagi <= v0.4.0) migrates to both
//!   channels on load; explicit per-channel keys win over it.
//! - Native writes are atomic (temp + rename).
//! - `exists` separates a first run (apply the project's `initial_fullscreen`)
//!   from a returning player (honor their saved choice).

use crate::game_id::GameId;

/// First-boot music volume. Also the Shift+M unmute target for music.
pub const DEFAULT_MUSIC_VOLUME: f32 = 1.0;
/// First-boot sfx volume. Also the Shift+M unmute target for sfx.
pub const DEFAULT_SFX_VOLUME: f32 = 1.0;
/// First-boot fullscreen state. False so the player picks via Alt+Enter.
const DEFAULT_FULLSCREEN: bool = false;
/// First-boot display rotation. 0 so games render upright by default.
const DEFAULT_ROTATION: u16 = 0;

/// Normalizes any degree value to the nearest valid 90deg increment
/// (0/90/180/270). Guards against garbage loaded from disk.
pub fn normalize_rotation(deg: i32) -> u16 {
    (deg.rem_euclid(360) / 90 * 90) as u16
}

/// Bumps rotation one 90deg step in `dir` (-1 / +1), wrapping around.
pub fn step_rotation(current: u16, dir: i32) -> u16 {
    normalize_rotation(current as i32 + dir * 90)
}

#[cfg(not(target_os = "emscripten"))]
const SETTINGS_FILE: &str = "settings.json";

/// User-tunable settings, loaded once at session creation and held on the
/// session for hotkeys to read/mutate.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Music output volume, clamped to `0.0..=1.0` on apply.
    /// `0.0` is muted; Shift+M flips between `0.0` and the defaults.
    pub music_volume: f32,
    /// SFX output volume, clamped to `0.0..=1.0` on apply.
    pub sfx_volume: f32,
    /// Borderless fullscreen state. Alt+Enter toggles and persists.
    pub fullscreen: bool,
    /// Display rotation in degrees clockwise; one of 0/90/180/270.
    /// Rotates the whole game (world, pause menu, shaders) at the final
    /// blit. Useful for vertical arcade games on rotated monitors.
    pub rotation: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            fullscreen: DEFAULT_FULLSCREEN,
            rotation: DEFAULT_ROTATION,
        }
    }
}

/// Absolute path to `settings.json` for `game_id`. Native-only; on web
/// there's no file path, just a localStorage key.
#[cfg(not(target_os = "emscripten"))]
pub fn settings_path(game_id: &GameId) -> std::io::Result<std::path::PathBuf> {
    Ok(crate::save::save_dir(game_id)?.join(SETTINGS_FILE))
}

/// Whether a settings blob has been saved for `game_id`. Used to tell a
/// first run (apply the project's `initial_fullscreen`) from a returning
/// player (honor their saved fullscreen choice).
pub fn exists(game_id: &GameId) -> bool {
    matches!(read_blob(game_id), Ok(Some(_)))
}

/// Loads stored settings. Returns defaults on any failure (missing, parse
/// error, IO error); errors log to stderr but never panic.
pub fn load(game_id: &GameId) -> Settings {
    let body = match read_blob(game_id) {
        Ok(Some(s)) => s,
        Ok(None) => return Settings::default(),
        Err(e) => {
            crate::msg::err!("settings: read error: {e}; using defaults");
            return Settings::default();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            crate::msg::err!("settings: parse error: {e}; using defaults");
            return Settings::default();
        }
    };
    parse(&value)
}

// `volume` is the legacy single-channel key written by Usagi <= v0.4.0.
// On load, missing `music_volume` / `sfx_volume` fields fall back to
// this so users don't lose their preferences when they update.
fn parse(value: &serde_json::Value) -> Settings {
    let defaults = Settings::default();
    let legacy = value
        .get("volume")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);
    let read_f32 = |key: &str| value.get(key).and_then(|v| v.as_f64()).map(|v| v as f32);
    Settings {
        music_volume: read_f32("music_volume")
            .or(legacy)
            .unwrap_or(defaults.music_volume),
        sfx_volume: read_f32("sfx_volume")
            .or(legacy)
            .unwrap_or(defaults.sfx_volume),
        fullscreen: value
            .get("fullscreen")
            .and_then(|v| v.as_bool())
            .unwrap_or(defaults.fullscreen),
        rotation: value
            .get("rotation")
            .and_then(|v| v.as_i64())
            .map(|v| normalize_rotation(v as i32))
            .unwrap_or(defaults.rotation),
    }
}

/// Persists settings. Native writes are atomic (tempfile + rename); web
/// routes through the shared localStorage shim.
pub fn write(game_id: &GameId, settings: &Settings) -> std::io::Result<()> {
    let json = serde_json::json!({
        "music_volume": settings.music_volume,
        "sfx_volume": settings.sfx_volume,
        "fullscreen": settings.fullscreen,
        "rotation": settings.rotation,
    });
    let body = serde_json::to_string_pretty(&json)
        .map_err(|e| std::io::Error::other(format!("serialize settings: {e}")))?;
    write_blob(game_id, &body)
}

#[cfg(not(target_os = "emscripten"))]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    let path = settings_path(game_id)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    let path = settings_path(game_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(target_os = "emscripten")]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    crate::save::kv_read(&format!("usagi.settings.{}", game_id.as_str()))
}

#[cfg(target_os = "emscripten")]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    crate::save::kv_write(&format!("usagi.settings.{}", game_id.as_str()), body)
}

#[cfg(test)]
mod tests;
