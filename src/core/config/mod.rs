//! core/config/mod.rs (v4.7)
//!
//! Project config: frontmatter > usagi.conf > deprecated `_config()`, merged
//! per-field. Text sources parse once and feed both the pre-script dimension
//! seed and the authoritative resolve.
//!
//! Layout: `parse.rs` turns each source into a `Partial`; `merge.rs` combines
//! them. `Partial` stays here so tests can construct its private fields (same
//! ruling as `InputState` / `FsBacked`).
//!
//! Invariants:
//! - "Unset" stays distinct from "set to default": every `Partial` field is Option.
//! - Only `usagi.conf` warns on bad values / unknown keys.
//! - A broken source falls back to defaults; `_config` errors land in the overlay.

mod merge;
mod parse;

use crate::core::vfs::VirtualFs;
use mlua::prelude::*;

/// Game render dimensions. Travels as a unit through window sizing, RT
/// creation, view transform, capture, and pause layout.
#[derive(Debug, Clone, Copy)]
pub struct Resolution {
    pub w: f32,
    pub h: f32,
}

impl Resolution {
    pub const DEFAULT: Self = Self { w: 320.0, h: 180.0 };
}

impl Default for Resolution {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Default `sprites.png` cell side. Mirrored to Lua as `usagi.SPRITE_SIZE`.
pub const DEFAULT_SPRITE_SIZE: i32 = 16;

/// Retained GIF buffer duration.
pub const DEFAULT_GIF_LENGTH: f32 = 5.0;

/// Integer-upscale policy for the game-RT blit. `On`/`Off` keep the historical
/// `pixel_perfect = true|false` behavior; `Auto` is the v4.3 high-DPI mode:
/// it floors to the integer scale only when that loses no more than 15% of
/// the continuous fit, so a 2.3x window still gets crisp 2x but a 2.6x
/// window keeps the fractional 2.6x instead of wasting 25% of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PixelPerfect {
    #[default]
    Off,
    On,
    Auto,
}

/// How the fixed-resolution game RT maps onto the window (v4.3, Android
/// rotation and any resized window). `Letterbox` is the historical fit:
/// uniform scale, centered, black bars. `Stretch` ignores aspect and fills
/// the window edge-to-edge. `Cover` keeps a uniform scale but fills the
/// window, cropping the overflow — square pixels with no bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenFit {
    #[default]
    Letterbox,
    Stretch,
    Cover,
}

/// Device orientation a game wants, exported into the APK manifest's
/// `android:screenOrientation` (v4.3). `None`/`Sensor` = today's behavior:
/// the activity follows the sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenOrientation {
    #[default]
    Sensor,
    Portrait,
    Landscape,
}

impl ScreenOrientation {
    /// `android:screenOrientation` value; `None` omits the attribute.
    pub fn manifest_attr(self) -> Option<&'static str> {
        match self {
            ScreenOrientation::Sensor => None,
            ScreenOrientation::Portrait => Some("portrait"),
            ScreenOrientation::Landscape => Some("sensorLandscape"),
        }
    }
}

/// Runtime environments the touch overlay can target (v4.4). A bitset so a
/// single conf value can list several: `show_touch_controls = "web,android"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TouchPlatforms(pub u8);

impl TouchPlatforms {
    pub const ANDROID: Self = Self(1 << 0);
    pub const WEB: Self = Self(1 << 1);
    pub const DESKTOP: Self = Self(1 << 2);
    /// Linux + macOS + Windows (every build that is not android/web).
    pub const ALL: Self = Self(0b111);

    /// The environment this build runs in.
    pub fn current() -> Self {
        #[cfg(target_os = "android")]
        {
            Self::ANDROID
        }
        #[cfg(target_os = "emscripten")]
        {
            Self::WEB
        }
        #[cfg(not(any(target_os = "android", target_os = "emscripten")))]
        {
            Self::DESKTOP
        }
    }

    /// True when the current build's environment is in the set.
    pub fn matches_current(self) -> bool {
        (self.0 & Self::current().0) != 0
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Human-readable token list, in declaration order; empty set = "never".
    pub fn describe(self) -> String {
        let mut out = Vec::new();
        if self.contains(Self::ANDROID) {
            out.push("android");
        }
        if self.contains(Self::WEB) {
            out.push("web");
        }
        if self.contains(Self::DESKTOP) {
            out.push("desktop");
        }
        if out.is_empty() {
            "never".into()
        } else {
            out.join(",")
        }
    }
}

/// Where (and whether) the virtual touch overlay draws (v4.4). Replaces the
/// old boolean `show_touch_controls`, which was all-or-nothing on every
/// platform:
///
/// - `never` (historical `false`): no overlay anywhere.
/// - `always` (historical `true`): overlay everywhere buttons exist.
/// - platform tokens — `android`, `web`, `desktop`, `mobile` (= android+web)
///   — draw the overlay only in the listed environments, comma-separated
///   (`"web,android"` ships the overlay on phones and the web build but not
///   on desktop).
/// - `detect`: overlay starts hidden and appears permanently the first time
///   a real touch event reaches the window — a phone/tablet shows controls
///   once touched, a keyboard+mouse machine never does. Combineable
///   (`"android,detect"`: always-on on Android, touch-activated elsewhere).
///
/// The overlay still needs `touch_buttons` and its sprites; the policy only
/// decides whether the overlay exists on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TouchControls {
    /// Environments where the overlay is always on.
    pub platforms: TouchPlatforms,
    /// Start hidden and show on the first real touch input.
    pub detect: bool,
}

impl TouchControls {
    /// The historical boolean: `true` = overlay everywhere, `false` = nowhere.
    pub fn from_bool(on: bool) -> Self {
        Self {
            platforms: if on {
                TouchPlatforms::ALL
            } else {
                TouchPlatforms::default()
            },
            detect: false,
        }
    }

    /// True when a device like this one gets the overlay now (platform match
    /// or detect — the detect start is handled by the overlay itself).
    pub fn enabled_on_current_platform(&self) -> bool {
        self.platforms.matches_current() || self.detect
    }

    /// Human-readable form for warnings; mirrors the conf syntax.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        let p = self.platforms.describe();
        if p != "never" {
            parts.push(p);
        }
        if self.detect {
            parts.push("detect".into());
        }
        if parts.is_empty() {
            "never".into()
        } else {
            parts.join(",")
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Display name; `ProjectName` supplies the path-derived fallback.
    pub name: Option<String>,
    /// Integer-only upscale with letterbox bars (`On`), fractional fit
    /// (`Off`), or high-DPI auto flooring (`Auto`).
    pub pixel_perfect: PixelPerfect,
    /// RT-to-window mapping: letterbox, stretch, or cover (see the enum).
    pub screen_fit: ScreenFit,
    /// Device orientation lock for the Android manifest (export-time only).
    /// `None` = follow the sensor (historical behavior).
    pub screen_orientation: Option<ScreenOrientation>,
    /// Reverse-DNS persistence namespace. `GameId::resolve` falls back when unset.
    pub game_id: Option<String>,
    /// 1-based `sprites.png` tile for the window icon. `None` = embedded default.
    pub icon: Option<u32>,
    pub resolution: Resolution,
    pub sprite_size: i32,
    /// When false, the whole pause overlay is disabled.
    pub pause_menu: bool,
    /// Named-image atlas (v1.4): pack `sprites/*.png` into 2048x2048 pages at
    /// load so N named images cost ~4 texture binds instead of N. The kill
    /// switch for the rare driver that hates sub-rect sampling.
    pub sprite_atlas: bool,
    /// Default-bindings override from `usagi.conf` (`bind_btn3 = KEY_LSHIFT,
    /// KEY_U`), indexed by action - 1 (the `ACTION_*` order: left, right, up,
    /// down, btn1..btn6, start). `None` = the action keeps its built-in
    /// keyboard row. Replaces the DEFAULTS a project ships; the pause menu's
    /// runtime remap layers on top exactly as before.
    pub bindings: Vec<Option<Vec<String>>>,
    /// Auto-pause while the window/tab is unfocused.
    pub pause_on_focus_lost: bool,
    /// Launch default only; a returning player's saved setting wins.
    pub initial_fullscreen: bool,
    pub gif_length: f32,
    /// Draw virtual touch buttons over the frame. The v4.4 selection
    /// (`never`/`always`/platform list/`detect`) decides where; an empty
    /// `touch_buttons` list still means nothing draws.
    pub show_touch_controls: TouchControls,
    /// Action IDs to expose in the overlay, in the order listed. Names are
    /// matched case-insensitively against `input::ACTION_NAMES` (`BTN1`,
    /// `LEFT`, `START`, …). Unknown names warn and skip at parse time.
    pub touch_buttons: Vec<u32>,
    /// Overlay button scale multiplier (v4.3). 1.0 = sprite's native size.
    pub touch_scale: f32,
    /// Overlay button opacity 0.0–1.0 (v4.3). 1.0 = fully opaque.
    pub touch_opacity: f32,
    /// Frame-rate cap override (v4.3). `None` = the engine default 60; the
    /// loop is always vsynced, so this only lowers the pacing above that.
    pub max_fps: Option<u32>,
    /// Fixed timestep (v4.5): seconds per `_update` step. `None` (default) =
    /// today's variable-dt loop, bit-for-bit. When set, `_update` runs N
    /// times per rendered frame with a constant dt (MAX_STEPS cap against
    /// the spiral of death), the subsystem tick seam steps with it, and
    /// `_draw` receives the leftover-accumulator fraction as a second arg
    /// for interpolation. Loop-contract knob, not a subsystem gate.
    pub fixed_update: Option<f32>,
    /// Boot splash (v4.6): the animated "MADE WITH USAGI ENGINE" gate plays
    /// before the game's first frame. Default on (engine branding, the
    /// Unity-personal analog); `splash = false` opts out for games that ship
    /// their own opening or cannot spare the 1.8 s. Any input skips it.
    pub splash: bool,
    /// Dev console toggle key (v4.6, P2.4): a `KEY_TABLE` name pressed WITH
    /// Ctrl (Ctrl is fixed so a plain key never collides with game
    /// bindings). Default "KEY_BACKTICK". An unknown name warns and falls
    /// back at boot.
    pub console_key: String,
    /// Android manifest `versionCode` (export-time only, v4.3).
    pub android_version_code: Option<u32>,
    /// Android manifest `versionName` (export-time only, v4.3).
    pub android_version_name: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: None,
            pixel_perfect: PixelPerfect::Off,
            screen_fit: ScreenFit::Letterbox,
            screen_orientation: None,
            game_id: None,
            icon: None,
            resolution: Resolution::DEFAULT,
            sprite_size: DEFAULT_SPRITE_SIZE,
            pause_menu: true,
            sprite_atlas: true,
            bindings: default_bindings(),
            pause_on_focus_lost: true,
            initial_fullscreen: false,
            gif_length: DEFAULT_GIF_LENGTH,
            show_touch_controls: TouchControls::from_bool(false),
            touch_buttons: Vec::new(),
            touch_scale: 1.0,
            touch_opacity: 1.0,
            max_fps: None,
            fixed_update: None,
            splash: true,
            console_key: "KEY_BACKTICK".to_string(),
            android_version_code: None,
            android_version_name: None,
        }
    }
}

/// One source's contribution. Every field optional so unset survives the merge.
/// Defined here for test-visible private fields; parsing lives in `parse.rs`.
#[derive(Debug, Default, Clone)]
struct Partial {
    name: Option<String>,
    pixel_perfect: Option<PixelPerfect>,
    screen_fit: Option<ScreenFit>,
    screen_orientation: Option<ScreenOrientation>,
    game_id: Option<String>,
    icon: Option<u32>,
    game_width: Option<f32>,
    game_height: Option<f32>,
    sprite_size: Option<i32>,
    pause_menu: Option<bool>,
    sprite_atlas: Option<bool>,
    bindings: Option<Vec<Option<Vec<String>>>>,
    pause_on_focus_lost: Option<bool>,
    initial_fullscreen: Option<bool>,
    gif_length: Option<f32>,
    show_touch_controls: Option<TouchControls>,
    touch_buttons: Option<String>,
    touch_scale: Option<f32>,
    touch_opacity: Option<f32>,
    max_fps: Option<u32>,
    fixed_update: Option<f32>,
    splash: Option<bool>,
    console_key: Option<String>,
    android_version_code: Option<u32>,
    android_version_name: Option<String>,
}

/// Parsed text sources, held opaquely by the session so the seed and the
/// authoritative resolve share one read of the files.
#[derive(Debug, Default, Clone)]
pub struct TextSources {
    fm: Partial,
    conf: Partial,
}

impl Config {
    pub fn read_text_sources(vfs: &dyn VirtualFs, warn: bool) -> TextSources {
        TextSources {
            fm: parse::frontmatter_from_vfs(vfs, warn),
            conf: parse::conf_from_vfs(vfs, warn),
        }
    }

    /// Quiet resolve from text alone, for the pre-`load_script` dimension seed.
    pub fn from_text(text: &TextSources) -> Self {
        merge::combine(None, text.conf.clone(), text.fm.clone(), false)
    }

    pub fn resolve(lua: &Lua, text: &TextSources, error_sink: Option<&mut Option<String>>) -> Self {
        merge::combine(
            parse::lua_partial(lua, error_sink),
            text.conf.clone(),
            text.fm.clone(),
            true,
        )
    }

    /// Export/tools path. Boots a throwaway VM only when the script mentions
    /// `_config`; otherwise the text sources are the whole story. Any failure
    /// returns defaults so the caller keeps moving.
    #[cfg(not(target_os = "emscripten"))]
    pub fn read_for_export(script_path: &std::path::Path) -> Self {
        use crate::core::api::{register_data_api, setup_api};
        use crate::core::assets::{install_require, load_script};
        use crate::core::vfs::FsBacked;
        use std::rc::Rc;
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(script_path));
        let text = Self::read_text_sources(vfs.as_ref(), true);
        let has_config = vfs
            .read_script()
            .is_some_and(|b| String::from_utf8_lossy(&b).contains("_config"));
        if !has_config {
            return merge::combine(None, text.conf.clone(), text.fm.clone(), true);
        }
        // Match the runtime: unsafe_new so user `_config()` can use `debug.*`.
        let lua = unsafe { Lua::unsafe_new() };
        if setup_api(&lua, false).is_err()
            || install_require(&lua, vfs.clone()).is_err()
            || register_data_api(&lua, vfs.clone()).is_err()
            || load_script(&lua, vfs.as_ref()).is_err()
        {
            return Self::default();
        }
        Self::resolve(&lua, &text, None)
    }
}

/// Parses the v4.4 `show_touch_controls` selection: `never` / `always`,
/// platform tokens (`android`, `web`, `desktop`, `mobile`), and `detect`,
/// optionally comma-separated (`"web,android"`, `"android,detect"`). The
/// historical booleans are handled by the caller in `parse.rs`. Unknown
/// tokens warn and drop the whole value to `None` (the default `never`
/// applies) — for a visibility switch, a typo must not silently turn the
/// overlay on somewhere the developer did not intend.
pub(super) fn parse_touch_controls(value: &str, key: &str, warn: bool) -> Option<TouchControls> {
    let mut platforms = TouchPlatforms::default();
    let mut detect = false;
    let mut saw_any = false;
    for raw in value.split(',') {
        let token = raw.trim().to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        saw_any = true;
        match token.as_str() {
            "never" | "off" => {}
            "always" | "on" => platforms = platforms.union(TouchPlatforms::ALL),
            "android" => platforms = platforms.union(TouchPlatforms::ANDROID),
            "web" => platforms = platforms.union(TouchPlatforms::WEB),
            "desktop" => platforms = platforms.union(TouchPlatforms::DESKTOP),
            "mobile" => {
                platforms = platforms.union(TouchPlatforms::ANDROID);
                platforms = platforms.union(TouchPlatforms::WEB);
            }
            "detect" | "touch" => detect = true,
            _ => {
                if warn {
                    crate::msg::warn!(
                        "usagi.conf: '{key}' expects never, always, android, web, desktop, \
                         mobile, or detect (comma-separated), got '{value}'"
                    );
                }
                return None;
            }
        }
    }
    if !saw_any {
        return None;
    }
    Some(TouchControls { platforms, detect })
}

/// Splits a comma-separated `touch_buttons` string into action IDs.
/// Case-insensitive against `input::ACTION_NAMES`; unknown names warn once
/// and are skipped, so a typo doesn't crash boot. Duplicates are collapsed.
pub(super) fn parse_touch_buttons(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for raw in s.split(',') {
        let name = raw.trim();
        if name.is_empty() {
            continue;
        }
        let Some(idx) = crate::core::input::ACTION_NAMES
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))
        else {
            crate::msg::warn!("touch_buttons: unknown action '{name}'");
            continue;
        };
        let id = (idx + 1) as u32;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests;

/// Eleven `None` rows, in `ACTION_*` order — the Config default keeps every
/// built-in binding row intact.
fn default_bindings() -> Vec<Option<Vec<String>>> {
    vec![None; 11]
}
