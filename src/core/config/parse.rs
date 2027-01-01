//! core/config/parse.rs (v1.7)
//!
//! Per-source parsing into `Partial`. Invalid values drop to `None`; only
//! `usagi.conf` warns, because frontmatter shares the file with prose comments
//! that may legitimately contain `=`.

use super::Partial;
use crate::core::vfs::VirtualFs;
use mlua::prelude::*;

/// Only affects warning verbosity, not parsing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    Frontmatter,
    Conf,
}

/// Parse to `$t`, accept only values satisfying `$ok`, else warn (conf only).
macro_rules! num_parser {
    ($name:ident, $t:ty, $n:ident => $ok:expr, $expects:literal) => {
        fn $name(value: &str, key: &str, warn: bool) -> Option<$t> {
            match value.parse::<$t>() {
                Ok($n) if $ok => Some($n),
                _ => {
                    if warn {
                        crate::msg::warn!(
                            "usagi.conf: '{key}' expects {}, got '{value}'",
                            $expects
                        );
                    }
                    None
                }
            }
        }
    };
}

num_parser!(parse_non_infinite_float, f32, n => n.is_finite(), "a non-infinite number");

/// `fixed_update` accepts a decimal seconds value or a `num/den` fraction
/// (`fixed_update = 1/60` — the exact form the fixed-step docs use). Both
/// must be finite and > 0.
fn parse_step_seconds(value: &str, key: &str, warn: bool) -> Option<f32> {
    let parsed = if let Some((num, den)) = value.split_once('/') {
        match (num.trim().parse::<f32>(), den.trim().parse::<f32>()) {
            (Ok(n), Ok(d)) if d != 0.0 => Some(n / d),
            _ => None,
        }
    } else {
        value.parse::<f32>().ok()
    };
    match parsed {
        Some(n) if n.is_finite() && n > 0.0 => Some(n),
        _ => {
            if warn {
                crate::msg::warn!(
                    "usagi.conf: '{key}' expects seconds > 0 (decimal or num/den like 1/60), got '{value}'"
                );
            }
            None
        }
    }
}
num_parser!(parse_positive_float, f32, n => n.is_finite() && n >= 1., "a positive, non-infinite number");
num_parser!(parse_positive_int, i32, n => n >= 1, "an integer >= 1");

fn parse_index(value: &str, key: &str, warn: bool) -> Option<u32> {
    match value.parse::<u32>() {
        Ok(n) => Some(n),
        Err(_) => {
            if warn {
                crate::msg::warn!("usagi.conf: '{key}' expects a whole number, got '{value}'");
            }
            None
        }
    }
}

fn parse_bool(value: &str, key: &str, warn: bool) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => {
            if warn {
                crate::msg::warn!("usagi.conf: '{key}' expects true or false, got '{value}'");
            }
            None
        }
    }
}

/// `pixel_perfect` accepts the historical `true`/`false` plus the v4.3
/// `auto` high-DPI mode.
fn parse_pixel_perfect(value: &str, key: &str, warn: bool) -> Option<super::PixelPerfect> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "on" => Some(super::PixelPerfect::On),
        "false" | "off" => Some(super::PixelPerfect::Off),
        "auto" => Some(super::PixelPerfect::Auto),
        _ => {
            if warn {
                crate::msg::warn!(
                    "usagi.conf: '{key}' expects true, false, or auto, got '{value}'"
                );
            }
            None
        }
    }
}

fn parse_screen_fit(value: &str, key: &str, warn: bool) -> Option<super::ScreenFit> {
    match value.to_ascii_lowercase().as_str() {
        "letterbox" | "fit" => Some(super::ScreenFit::Letterbox),
        "stretch" | "fill" => Some(super::ScreenFit::Stretch),
        "cover" | "crop" => Some(super::ScreenFit::Cover),
        _ => {
            if warn {
                crate::msg::warn!(
                    "usagi.conf: '{key}' expects letterbox, stretch, or cover, got '{value}'"
                );
            }
            None
        }
    }
}

fn parse_screen_orientation(
    value: &str,
    key: &str,
    warn: bool,
) -> Option<super::ScreenOrientation> {
    match value.to_ascii_lowercase().as_str() {
        "sensor" => Some(super::ScreenOrientation::Sensor),
        "portrait" => Some(super::ScreenOrientation::Portrait),
        "landscape" => Some(super::ScreenOrientation::Landscape),
        _ => {
            if warn {
                crate::msg::warn!(
                    "usagi.conf: '{key}' expects sensor, portrait, or landscape, got '{value}'"
                );
            }
            None
        }
    }
}

/// `bind_<action> = KEY_A, KEY_B` — a project-level default-binding row.
/// Tokens are validated at install time (core/input knows the key table);
/// here we only split, trim, and index the action name.
fn parse_bind_row(p: &mut Partial, key: &str, value: &str, warn: bool) {
    let action = &key["bind_".len()..];
    let Some(row) = bind_row_index(action) else {
        if warn {
            crate::msg::warn!(
                "usagi.conf: '{key}' expects an action name (left, right, up, down, btn1..btn6, start), got '{action}'"
            );
        }
        return;
    };
    let tokens: Vec<String> = value
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        if warn {
            crate::msg::warn!("usagi.conf: '{key}' needs at least one key token");
        }
        return;
    }
    let rows = p.bindings.get_or_insert_with(|| vec![None; 11]);
    rows[row] = Some(tokens);
}

/// Action name -> row index, in the `ACTION_*` order.
fn bind_row_index(action: &str) -> Option<usize> {
    match action {
        "left" => Some(0),
        "right" => Some(1),
        "up" => Some(2),
        "down" => Some(3),
        "btn1" => Some(4),
        "btn2" => Some(5),
        "btn3" => Some(6),
        "btn4" => Some(7),
        "btn5" => Some(8),
        "btn6" => Some(9),
        "start" => Some(10),
        _ => None,
    }
}

/// Empty values are ignored so `name =` falls through to a lower source
/// instead of clobbering it with an empty string.
fn apply_pair(p: &mut Partial, key: &str, value: &str, source: Source, warn: bool) {
    if value.is_empty() {
        return;
    }
    let warn = warn && source == Source::Conf;
    match key {
        "name" => p.name = Some(value.to_string()),
        "game_id" => p.game_id = Some(value.to_string()),
        "pixel_perfect" => p.pixel_perfect = parse_pixel_perfect(value, key, warn),
        "screen_fit" => p.screen_fit = parse_screen_fit(value, key, warn),
        "screen_orientation" => p.screen_orientation = parse_screen_orientation(value, key, warn),
        "pause_menu" => p.pause_menu = parse_bool(value, key, warn),
        "sprite_atlas" => p.sprite_atlas = parse_bool(value, key, warn),
        k if k.starts_with("bind_") => parse_bind_row(p, k, value, warn),
        "pause_on_focus_lost" => p.pause_on_focus_lost = parse_bool(value, key, warn),
        "initial_fullscreen" => p.initial_fullscreen = parse_bool(value, key, warn),
        "game_width" => p.game_width = parse_positive_float(value, key, warn),
        "game_height" => p.game_height = parse_positive_float(value, key, warn),
        "sprite_size" => p.sprite_size = parse_positive_int(value, key, warn),
        "icon" => p.icon = parse_index(value, key, warn),
        "gif_length" => p.gif_length = parse_non_infinite_float(value, key, warn),
        // v4.4: booleans keep the historical meaning (true = overlay
        // everywhere, false = nowhere); anything else parses as the token
        // selection ("android", "web,detect", …). parse_bool runs quiet so
        // a non-boolean string warns once, from the token parser only.
        "show_touch_controls" => {
            p.show_touch_controls = match parse_bool(value, key, false) {
                Some(b) => Some(super::TouchControls::from_bool(b)),
                None => super::parse_touch_controls(value, key, warn),
            };
        }
        "touch_buttons" => p.touch_buttons = Some(value.to_string()),
        "touch_scale" => {
            p.touch_scale = match value.parse::<f32>() {
                Ok(n) if n.is_finite() && n > 0.0 => Some(n),
                _ => {
                    if warn {
                        crate::msg::warn!(
                            "usagi.conf: '{key}' expects a positive number, got '{value}'"
                        );
                    }
                    None
                }
            };
        }
        "touch_opacity" => {
            p.touch_opacity = match value.parse::<f32>() {
                Ok(n) if (0.0..=1.0).contains(&n) => Some(n),
                _ => {
                    if warn {
                        crate::msg::warn!(
                            "usagi.conf: '{key}' expects a number between 0.0 and 1.0, got '{value}'"
                        );
                    }
                    None
                }
            };
        }
        "max_fps" => p.max_fps = parse_positive_int(value, key, warn).map(|v| v as u32),
        // v4.5: decimal seconds or a num/den fraction ("1/60").
        "fixed_update" => p.fixed_update = parse_step_seconds(value, key, warn),
        // v4.6: the boot splash gate; default on, `false` opts out.
        "splash" => p.splash = parse_bool(value, key, warn),
        // v4.6: the dev console toggle key (a KEY_TABLE name; Ctrl is fixed).
        "console_key" => {
            if value.is_empty() || value.contains(' ') {
                if warn {
                    crate::msg::warn!(
                        "usagi.conf: 'console_key' expects one KEY_TABLE name, got '{value}'"
                    );
                }
            } else {
                p.console_key = Some(value.to_ascii_uppercase());
            }
        }
        "android_version_code" => {
            p.android_version_code = parse_positive_int(value, key, warn).map(|v| v as u32)
        }
        "android_version_name" => p.android_version_name = Some(value.to_string()),
        _ => {
            if warn {
                crate::msg::warn!("usagi.conf: unknown key '{key}'");
            }
        }
    }
}

/// Reads the leading `--` comment block. Stops at the first non-comment line
/// (a blank line ends it too). Comment lines without `=` are prose.
pub(super) fn frontmatter_partial(script: &str, warn: bool) -> Partial {
    let mut p = Partial::default();
    for line in script.lines() {
        let Some(rest) = line.trim_start().strip_prefix("--") else {
            break;
        };
        let rest = rest.trim();
        if let Some((k, v)) = rest.split_once('=') {
            apply_pair(&mut p, k.trim(), v.trim(), Source::Frontmatter, warn);
        }
    }
    p
}

pub(super) fn conf_partial(text: &str, warn: bool) -> Partial {
    let mut p = Partial::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split_once('=') {
            Some((k, v)) => apply_pair(&mut p, k.trim(), v.trim(), Source::Conf, warn),
            None => {
                if warn {
                    crate::msg::warn!("usagi.conf: ignoring malformed line '{line}'");
                }
            }
        }
    }
    p
}

/// Some editors prepend a BOM, which would otherwise hide the first line.
pub(super) fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

pub(super) fn frontmatter_from_vfs(vfs: &dyn VirtualFs, warn: bool) -> Partial {
    match vfs.read_script() {
        Some(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            frontmatter_partial(strip_bom(&text), warn)
        }
        None => Partial::default(),
    }
}

pub(super) fn conf_from_vfs(vfs: &dyn VirtualFs, warn: bool) -> Partial {
    match vfs.read_file("usagi.conf") {
        Some(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            conf_partial(strip_bom(&text), warn)
        }
        None => Partial::default(),
    }
}

impl Partial {
    /// Invalid values drop silently, matching the historical runtime behavior
    /// of keeping the default rather than erroring.
    fn from_lua_table(tbl: &LuaTable) -> Self {
        let mut p = Self::default();
        if let Ok(Some(t)) = tbl.get::<Option<String>>("name") {
            p.name = Some(t);
        }
        // `pixel_perfect` accepts a bool or the string "auto" from `_config()`.
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pixel_perfect") {
            p.pixel_perfect = Some(if b {
                super::PixelPerfect::On
            } else {
                super::PixelPerfect::Off
            });
        } else if let Ok(Some(s)) = tbl.get::<Option<String>>("pixel_perfect") {
            p.pixel_perfect = parse_pixel_perfect(&s, "pixel_perfect", false);
        }
        if let Ok(Some(s)) = tbl.get::<Option<String>>("screen_fit") {
            p.screen_fit = parse_screen_fit(&s, "screen_fit", false);
        }
        if let Ok(Some(s)) = tbl.get::<Option<String>>("screen_orientation") {
            p.screen_orientation = parse_screen_orientation(&s, "screen_orientation", false);
        }
        if let Ok(Some(t)) = tbl.get::<Option<String>>("game_id") {
            p.game_id = Some(t);
        }
        if let Ok(Some(n)) = tbl.get::<Option<u32>>("icon") {
            p.icon = Some(n);
        }
        if let Ok(Some(w)) = tbl.get::<Option<f32>>("game_width")
            && w >= 1.0
        {
            p.game_width = Some(w);
        }
        if let Ok(Some(h)) = tbl.get::<Option<f32>>("game_height")
            && h >= 1.0
        {
            p.game_height = Some(h);
        }
        if let Ok(Some(s)) = tbl.get::<Option<i32>>("sprite_size")
            && s >= 1
        {
            p.sprite_size = Some(s);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("sprite_atlas") {
            p.sprite_atlas = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pause_menu") {
            p.pause_menu = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pause_on_focus_lost") {
            p.pause_on_focus_lost = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("initial_fullscreen") {
            p.initial_fullscreen = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("splash") {
            p.splash = Some(b);
        }
        if let Ok(Some(k)) = tbl.get::<Option<String>>("console_key") {
            let k = k.trim().to_string();
            if !k.is_empty() && !k.contains(' ') {
                p.console_key = Some(k.to_ascii_uppercase());
            }
        }
        if let Ok(Some(g)) = tbl.get::<Option<f32>>("gif_length")
            && g.is_finite()
        {
            p.gif_length = Some(g);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("show_touch_controls") {
            p.show_touch_controls = Some(super::TouchControls::from_bool(b));
        } else if let Ok(Some(s)) = tbl.get::<Option<String>>("show_touch_controls") {
            p.show_touch_controls = super::parse_touch_controls(&s, "show_touch_controls", true);
        }
        if let Ok(Some(s)) = tbl.get::<Option<String>>("touch_buttons") {
            p.touch_buttons = Some(s);
        }
        if let Ok(Some(v)) = tbl.get::<Option<f32>>("touch_scale")
            && v.is_finite()
            && v > 0.0
        {
            p.touch_scale = Some(v);
        }
        if let Ok(Some(v)) = tbl.get::<Option<f32>>("touch_opacity")
            && (0.0..=1.0).contains(&v)
        {
            p.touch_opacity = Some(v);
        }
        if let Ok(Some(v)) = tbl.get::<Option<u32>>("max_fps")
            && v >= 1
        {
            p.max_fps = Some(v);
        }
        // `_config` values are Lua numbers (no fraction syntax there).
        if let Ok(Some(v)) = tbl.get::<Option<f32>>("fixed_update")
            && v.is_finite()
            && v > 0.0
        {
            p.fixed_update = Some(v);
        }
        if let Ok(Some(v)) = tbl.get::<Option<u32>>("android_version_code")
            && v >= 1
        {
            p.android_version_code = Some(v);
        }
        if let Ok(Some(v)) = tbl.get::<Option<String>>("android_version_name") {
            p.android_version_name = Some(v);
        }
        p
    }
}

/// Missing `_config` returns `None`. A `_config` that raises or returns a
/// non-table fills `error_sink` and returns `None`. Presence always warns.
pub(super) fn lua_partial(lua: &Lua, error_sink: Option<&mut Option<String>>) -> Option<Partial> {
    let config_fn = lua.globals().get::<LuaFunction>("_config").ok()?;
    crate::msg::warn!(
        "_config() is deprecated; move settings to usagi.conf or frontmatter comments"
    );
    match config_fn.call::<LuaTable>(()) {
        Ok(tbl) => Some(Partial::from_lua_table(&tbl)),
        Err(e) => {
            let msg = format!("_config: {}", e);
            crate::msg::err!("{}", msg);
            if let Some(sink) = error_sink {
                *sink = Some(msg);
            }
            None
        }
    }
}
