//! core/config/tests.rs (v2.3)
//!
//! Frontmatter/conf parsing, per-field precedence, validation rejection, BOM
//! tolerance, and the export-path merge. 17 tests.
//!
//! The three `pause_on_focus_lost` tests use `combine`'s 4-arg form
//! `(lua, conf, fm, warn)`; the arity was corrected in v1.1.

use super::merge::combine;
use super::parse::{conf_partial, frontmatter_partial, strip_bom};
use super::*;

#[test]
fn frontmatter_reads_leading_comment_block() {
    let p = frontmatter_partial(
        "-- a little shmup\n-- name = NEOGEAR\n-- game_width = 320\n-- pixel_perfect = true\n\nw = usagi.GAME_W\n",
        false,
    );
    assert_eq!(p.name.as_deref(), Some("NEOGEAR"));
    assert_eq!(p.game_width, Some(320.0));
    assert_eq!(p.pixel_perfect, Some(true));
}

#[test]
fn frontmatter_tolerates_spacing_around_equals() {
    assert_eq!(
        frontmatter_partial("--name=NEOGEAR\n", false)
            .name
            .as_deref(),
        Some("NEOGEAR")
    );
}

#[test]
fn frontmatter_keeps_spaces_inside_value() {
    assert_eq!(
        frontmatter_partial("-- name = Foo Bar Biz\n", false)
            .name
            .as_deref(),
        Some("Foo Bar Biz")
    );
}

#[test]
fn frontmatter_stops_at_first_non_comment_line() {
    let p = frontmatter_partial("-- name = NEOGEAR\n\n-- game_width = 640\n", false);
    assert_eq!(p.name.as_deref(), Some("NEOGEAR"));
    assert_eq!(p.game_width, None);
}

#[test]
fn frontmatter_ignores_luals_annotations() {
    let p = frontmatter_partial("---@meta\n-- name = NEOGEAR\n", false);
    assert_eq!(p.name.as_deref(), Some("NEOGEAR"));
}

#[test]
fn conf_skips_blank_and_hash_comment_lines() {
    let p = conf_partial("# my game\n\nname = NEOGEAR\nsprite_size = 8\n", false);
    assert_eq!(p.name.as_deref(), Some("NEOGEAR"));
    assert_eq!(p.sprite_size, Some(8));
}

#[test]
fn empty_value_is_ignored() {
    assert!(conf_partial("name =\n", false).name.is_none());
}

#[test]
fn invalid_numbers_drop_to_none() {
    let p = conf_partial("game_width = wide\nsprite_size = 0\n", false);
    assert_eq!(p.game_width, None);
    assert_eq!(p.sprite_size, None);
}

#[test]
fn frontmatter_wins_over_conf_over_lua() {
    let fm = frontmatter_partial("-- name = FromFrontmatter\n", false);
    let conf = conf_partial("name = FromConf\ngame_id = com.conf.game\n", false);
    let lua = Partial {
        name: Some("FromLua".into()),
        sprite_size: Some(8),
        ..Partial::default()
    };
    let c = combine(Some(lua), conf, fm, false);
    assert_eq!(c.name.as_deref(), Some("FromFrontmatter"));
    assert_eq!(c.game_id.as_deref(), Some("com.conf.game"));
    assert_eq!(c.sprite_size, 8);
}

#[test]
fn unset_fields_fall_back_to_defaults() {
    let c = combine(None, Partial::default(), Partial::default(), false);
    assert!(c.name.is_none());
    assert_eq!(c.resolution.w, Resolution::DEFAULT.w);
    assert_eq!(c.sprite_size, DEFAULT_SPRITE_SIZE);
    assert_eq!(c.gif_length, DEFAULT_GIF_LENGTH);
    assert!(c.pause_menu);
    assert!(c.pause_on_focus_lost);
}

#[test]
fn pause_on_focus_lost_can_be_disabled_in_conf() {
    let c = combine(
        None,
        conf_partial("pause_on_focus_lost = false\n", false),
        Partial::default(),
        false,
    );
    assert!(!c.pause_on_focus_lost);
}

#[test]
fn pause_on_focus_lost_can_be_set_in_frontmatter() {
    let c = combine(
        None,
        Partial::default(),
        frontmatter_partial("-- pause_on_focus_lost = false\n", false),
        false,
    );
    assert!(!c.pause_on_focus_lost);
}

#[test]
fn frontmatter_wins_for_pause_on_focus_lost() {
    let fm = frontmatter_partial("-- pause_on_focus_lost = true\n", false);
    let conf = conf_partial("pause_on_focus_lost = false\n", false);
    let c = combine(None, conf, fm, false);
    assert!(c.pause_on_focus_lost);
}

#[test]
fn non_finite_dimensions_are_rejected() {
    // `f32::parse` accepts inf/nan; validation must not let them through.
    assert_eq!(conf_partial("game_width = inf\n", false).game_width, None);
    assert_eq!(conf_partial("game_height = nan\n", false).game_height, None);
    assert_eq!(conf_partial("gif_length = nan\n", false).gif_length, None);
}

#[test]
fn leading_bom_does_not_hide_first_line() {
    assert_eq!(
        frontmatter_partial(strip_bom("\u{feff}-- name = NEOGEAR\n"), false)
            .name
            .as_deref(),
        Some("NEOGEAR")
    );
    assert_eq!(
        conf_partial(strip_bom("\u{feff}name = NEOGEAR\n"), false)
            .name
            .as_deref(),
        Some("NEOGEAR")
    );
}

#[test]
fn read_text_merges_frontmatter_and_conf_through_vfs() {
    use crate::vfs::FsBacked;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.lua"),
        "-- name = FromFrontmatter\nfunction _init() end\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("usagi.conf"),
        "name = FromConf\ngame_width = 200\n",
    )
    .unwrap();
    let vfs = FsBacked::from_script_path(&dir.path().join("main.lua"));
    let c = Config::from_text(&Config::read_text_sources(&vfs, false));
    assert_eq!(c.name.as_deref(), Some("FromFrontmatter"));
    assert_eq!(c.resolution.w, 200.0);
}

// `read_for_export` is native-only, so the test that drives it is too.
#[cfg(not(target_os = "emscripten"))]
#[test]
fn export_merges_config_under_text_sources() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.lua");
    std::fs::write(
        &main,
        "-- name = FromFrontmatter\nfunction _config() return { game_id = \"com.x.y\", icon = 5 } end\n",
    )
    .unwrap();
    let c = Config::read_for_export(&main);
    assert_eq!(c.name.as_deref(), Some("FromFrontmatter"));
    assert_eq!(c.game_id.as_deref(), Some("com.x.y"));
    assert_eq!(c.icon, Some(5));
}

#[test]
fn parse_touch_buttons_accepts_comma_separated_names() {
    use crate::input::{ACTION_BTN1, ACTION_BTN2, ACTION_LEFT, ACTION_START};
    let ids = super::parse_touch_buttons("BTN1, BTN2, LEFT, START");
    assert_eq!(
        ids,
        vec![ACTION_BTN1, ACTION_BTN2, ACTION_LEFT, ACTION_START]
    );
}

#[test]
fn parse_touch_buttons_is_case_insensitive_and_skips_unknowns() {
    use crate::input::ACTION_BTN1;
    let ids = super::parse_touch_buttons("btn1,  , NOT_REAL, BTN1");
    assert_eq!(ids, vec![ACTION_BTN1], "unknowns skipped, dupes collapsed");
}
