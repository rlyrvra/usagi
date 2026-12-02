//! core/config/merge.rs (v1.1)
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
    merge!(pause_menu => c.pause_menu);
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
    c
}
