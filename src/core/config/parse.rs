//! core/config/parse.rs (v1.2)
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
        "pixel_perfect" => p.pixel_perfect = parse_bool(value, key, warn),
        "pause_menu" => p.pause_menu = parse_bool(value, key, warn),
        "pause_on_focus_lost" => p.pause_on_focus_lost = parse_bool(value, key, warn),
        "initial_fullscreen" => p.initial_fullscreen = parse_bool(value, key, warn),
        "game_width" => p.game_width = parse_positive_float(value, key, warn),
        "game_height" => p.game_height = parse_positive_float(value, key, warn),
        "sprite_size" => p.sprite_size = parse_positive_int(value, key, warn),
        "icon" => p.icon = parse_index(value, key, warn),
        "gif_length" => p.gif_length = parse_non_infinite_float(value, key, warn),
        "show_touch_controls" => p.show_touch_controls = parse_bool(value, key, warn),
        "touch_buttons" => p.touch_buttons = Some(value.to_string()),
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
        if let Ok(Some(t)) = tbl.get::<Option<bool>>("pixel_perfect") {
            p.pixel_perfect = Some(t);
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
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pause_menu") {
            p.pause_menu = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pause_on_focus_lost") {
            p.pause_on_focus_lost = Some(b);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("initial_fullscreen") {
            p.initial_fullscreen = Some(b);
        }
        if let Ok(Some(g)) = tbl.get::<Option<f32>>("gif_length")
            && g.is_finite()
        {
            p.gif_length = Some(g);
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("show_touch_controls") {
            p.show_touch_controls = Some(b);
        }
        if let Ok(Some(s)) = tbl.get::<Option<String>>("touch_buttons") {
            p.touch_buttons = Some(s);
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
