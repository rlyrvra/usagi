//! core/config/merge.rs (v1.5)
//!
//! Per-field precedence: frontmatter > usagi.conf > `_config()`. Warns when
//! more than one source set a field so the winner isn't a silent surprise.

use super::{Config, Partial, parse_touch_buttons};

/// Highest-precedence value for one field, warning when more than one source
/// set it.
fn pick<T: Clone>(
    field: &str,
    fm: Option<T>,
    conf: Option<T>,
    lua: Option<T>,
    warn: bool,
) -> Option<T> {
    if warn {
        let sources: Vec<&str> = [
            fm.as_ref().map(|_| "frontmatter"),
            conf.as_ref().map(|_| "usagi.conf"),
            lua.as_ref().map(|_| "_config"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if sources.len() >= 2 {
            crate::msg::warn!(
                "config: '{field}' set by {}; using {}",
                sources.join(" and "),
                sources[0]
            );
        }
    }
    fm.or(conf).or(lua)
}

/// `warn` is false for the pre-load seed so the authoritative resolve owns the
/// conflict logging.
pub(super) fn combine(lua: Option<Partial>, conf: Partial, fm: Partial, warn: bool) -> Config {
    let lua = lua.unwrap_or_default();
    macro_rules! pick {
        ($field:ident) => {
            pick(stringify!($field), fm.$field, conf.$field, lua.$field, warn)
        };
    }
    let mut c = Config {
        name: pick!(name),
        game_id: pick!(game_id),
        icon: pick!(icon),
        ..Default::default()
    };
    macro_rules! merge {
        ($field:ident => $target:expr) => {
            if let Some(v) = pick!($field) {
                $target = v;
            }
        };
    }
    merge!(pixel_perfect => c.pixel_perfect);
    if let Some(v) = pick!(screen_fit) {
        c.screen_fit = v;
    }
    if let Some(v) = pick!(screen_orientation) {
        // Sensor (the default) exports identically to "unset": no manifest
        // attribute. Keep the Option clean instead of storing Sensor.
        c.screen_orientation = if v == super::ScreenOrientation::Sensor {
            None
        } else {
            Some(v)
        };
    }
    merge!(pause_menu => c.pause_menu);
    merge!(sprite_atlas => c.sprite_atlas);
    // Bind rows merge row-wise: a frontmatter `bind_btn3` must not erase a
    // usagi.conf `bind_left`. Precedence stays per row: frontmatter > conf.
    let mut binds = lua.bindings.clone().unwrap_or_else(|| vec![None; 11]);
    for rows in [conf.bindings.clone(), fm.bindings.clone()]
        .into_iter()
        .flatten()
    {
        for (i, row) in rows.into_iter().enumerate() {
            if row.is_some() && i < 11 {
                binds[i] = row;
            }
        }
    }
    c.bindings = binds;
    merge!(pause_on_focus_lost => c.pause_on_focus_lost);
    merge!(initial_fullscreen => c.initial_fullscreen);
    merge!(game_width => c.resolution.w);
    merge!(game_height => c.resolution.h);
    merge!(sprite_size => c.sprite_size);
    merge!(gif_length => c.gif_length);
    merge!(show_touch_controls => c.show_touch_controls);
    if let Some(raw) = pick!(touch_buttons) {
        c.touch_buttons = parse_touch_buttons(&raw);
    }
    merge!(touch_scale => c.touch_scale);
    merge!(touch_opacity => c.touch_opacity);
    if let Some(v) = pick!(max_fps) {
        c.max_fps = Some(v);
    }
    if let Some(v) = pick!(fixed_update) {
        c.fixed_update = Some(v);
    }
    merge!(splash => c.splash);
    merge!(console_key => c.console_key);
    if let Some(v) = pick!(android_version_code) {
        c.android_version_code = Some(v);
    }
    if let Some(v) = pick!(android_version_name) {
        c.android_version_name = Some(v);
    }
    c
}
