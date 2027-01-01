//! core/config/tests.rs (v2.5)
//!
//! Frontmatter/conf parsing, per-field precedence, validation rejection, BOM
//! tolerance, and the export-path merge. 17 tests, plus the v4.3 wave-2
//! keys (pixel_perfect tri-state, screen_fit, screen_orientation,
//! touch_scale/opacity, max_fps, android_version_*) and the v4.4
//! show_touch_controls selection (bool back-compat, platform tokens,
//! detect, strict unknown-token rejection).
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
    assert_eq!(p.pixel_perfect, Some(crate::config::PixelPerfect::On));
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

// ---- v4.3 wave-2 keys ------------------------------------------------------

#[test]
fn pixel_perfect_accepts_auto_and_synonyms() {
    let p = conf_partial("pixel_perfect = auto\n", false);
    assert_eq!(p.pixel_perfect, Some(PixelPerfect::Auto));
    let p = conf_partial("pixel_perfect = on\n", false);
    assert_eq!(p.pixel_perfect, Some(PixelPerfect::On));
    let p = conf_partial("pixel_perfect = off\n", false);
    assert_eq!(p.pixel_perfect, Some(PixelPerfect::Off));
    // Garbage drops to None (default Off).
    let p = conf_partial("pixel_perfect = very-true\n", false);
    assert_eq!(p.pixel_perfect, None);
}

#[test]
fn screen_fit_and_orientation_parse_and_reject() {
    let p = conf_partial("screen_fit = stretch\n", false);
    assert_eq!(p.screen_fit, Some(ScreenFit::Stretch));
    let p = conf_partial("screen_fit = cover\n", false);
    assert_eq!(p.screen_fit, Some(ScreenFit::Cover));
    let p = conf_partial("screen_fit = letterbox\n", false);
    assert_eq!(p.screen_fit, Some(ScreenFit::Letterbox));
    let p = conf_partial("screen_fit = diagonal\n", false);
    assert_eq!(p.screen_fit, None);

    let p = conf_partial("screen_orientation = portrait\n", false);
    assert_eq!(p.screen_orientation, Some(ScreenOrientation::Portrait));
    let p = conf_partial("screen_orientation = landscape\n", false);
    assert_eq!(p.screen_orientation, Some(ScreenOrientation::Landscape));
    let p = conf_partial("screen_orientation = sensor\n", false);
    assert_eq!(p.screen_orientation, Some(ScreenOrientation::Sensor));
    let p = conf_partial("screen_orientation = sideways\n", false);
    assert_eq!(p.screen_orientation, None);
}

#[test]
fn merge_normalizes_sensor_orientation_to_unset() {
    // Sensor exports identically to unset: no manifest attribute.
    let conf = Partial {
        screen_orientation: Some(ScreenOrientation::Sensor),
        ..Default::default()
    };
    let c = combine(None, conf, Partial::default(), false);
    assert_eq!(c.screen_orientation, None);

    let conf = Partial {
        screen_orientation: Some(ScreenOrientation::Landscape),
        ..Default::default()
    };
    let c = combine(None, conf, Partial::default(), false);
    assert_eq!(c.screen_orientation, Some(ScreenOrientation::Landscape));
    assert_eq!(
        c.screen_orientation.map(|o| o.manifest_attr()),
        Some(Some("sensorLandscape"))
    );
}

#[test]
fn touch_overlay_keys_validate_ranges() {
    let p = conf_partial("touch_scale = 1.6\ntouch_opacity = 0.5\n", false);
    assert_eq!(p.touch_scale, Some(1.6));
    assert_eq!(p.touch_opacity, Some(0.5));
    let p = conf_partial("touch_opacity = 1.5\n", false);
    assert_eq!(p.touch_opacity, None);
    let p = conf_partial("touch_scale = 0\n", false);
    assert_eq!(p.touch_scale, None);
}

#[test]
fn max_fps_and_android_version_keys_parse() {
    let p = conf_partial(
        "max_fps = 120\nandroid_version_code = 7\nandroid_version_name = 1.1.0\n",
        false,
    );
    assert_eq!(p.max_fps, Some(120));
    assert_eq!(p.android_version_code, Some(7));
    assert_eq!(p.android_version_name.as_deref(), Some("1.1.0"));
    let p = conf_partial("max_fps = 0\n", false);
    assert_eq!(p.max_fps, None);
}

#[test]
fn show_touch_controls_bools_keep_historical_meaning() {
    // v4.4 made the key a selection, but `true`/`false` must keep meaning
    // "overlay everywhere / nowhere" so existing projects don't shift.
    let p = conf_partial("show_touch_controls = true\n", false);
    assert_eq!(p.show_touch_controls, Some(TouchControls::from_bool(true)));
    let c = combine(None, p, Partial::default(), false);
    assert_eq!(c.show_touch_controls, TouchControls::from_bool(true));
    assert_eq!(
        c.show_touch_controls.platforms,
        TouchPlatforms::ALL,
        "true historically drew the overlay on every platform"
    );

    let p = conf_partial("show_touch_controls = false\n", false);
    assert_eq!(p.show_touch_controls, Some(TouchControls::from_bool(false)));
    let c = combine(None, p, Partial::default(), false);
    assert!(c.show_touch_controls.platforms.is_empty());
    assert!(!c.show_touch_controls.detect);
}

#[test]
fn show_touch_controls_tokens_parse() {
    // Single platform tokens.
    let p = conf_partial("show_touch_controls = android\n", false);
    assert_eq!(
        p.show_touch_controls,
        Some(TouchControls {
            platforms: TouchPlatforms::ANDROID,
            detect: false,
        })
    );
    // Comma-separated list, mixed case + whitespace.
    let p = conf_partial("show_touch_controls = Web, Android\n", false);
    assert_eq!(
        p.show_touch_controls,
        Some(TouchControls {
            platforms: TouchPlatforms::WEB.union(TouchPlatforms::ANDROID),
            detect: false,
        })
    );
    // mobile = android + web; detect composes with platforms.
    let p = conf_partial("show_touch_controls = mobile, detect\n", false);
    assert_eq!(
        p.show_touch_controls,
        Some(TouchControls {
            platforms: TouchPlatforms::ANDROID.union(TouchPlatforms::WEB),
            detect: true,
        })
    );
    // always = every platform (same as the old true).
    let p = conf_partial("show_touch_controls = always\n", false);
    assert_eq!(p.show_touch_controls, Some(TouchControls::from_bool(true)));
    // never = nowhere (same as the old false); bare detect is detect-only.
    let p = conf_partial("show_touch_controls = never\n", false);
    assert_eq!(p.show_touch_controls, Some(TouchControls::from_bool(false)));
    let p = conf_partial("show_touch_controls = detect\n", false);
    assert_eq!(
        p.show_touch_controls,
        Some(TouchControls {
            platforms: TouchPlatforms::default(),
            detect: true,
        })
    );
}

#[test]
fn show_touch_controls_rejects_unknown_tokens_wholesale() {
    // A typo must not silently enable the overlay anywhere: the whole value
    // drops to None and the default (never) applies.
    let p = conf_partial("show_touch_controls = android, turbo\n", false);
    assert_eq!(p.show_touch_controls, None);
    let c = combine(None, p, Partial::default(), false);
    assert_eq!(c.show_touch_controls, TouchControls::from_bool(false));
    // The historical bool path still rejects garbage quietly.
    let p = conf_partial("show_touch_controls = 3\n", false);
    assert_eq!(p.show_touch_controls, None);
}

#[test]
fn touch_platforms_scoping_matches_current_build() {
    // Host tests run as a desktop build; the platform set must scope to it
    // (and only to it) out of the box.
    assert!(TouchPlatforms::DESKTOP.matches_current());
    assert!(!TouchPlatforms::ANDROID.matches_current());
    assert!(!TouchPlatforms::WEB.matches_current());
    assert!(TouchPlatforms::ALL.matches_current());
    // enabled_on_current_platform: platform match OR detect.
    let android_only = TouchControls {
        platforms: TouchPlatforms::ANDROID,
        detect: false,
    };
    assert!(
        !android_only.enabled_on_current_platform(),
        "an android-only overlay must not appear on a desktop build"
    );
    let detect_only = TouchControls {
        platforms: TouchPlatforms::default(),
        detect: true,
    };
    assert!(detect_only.enabled_on_current_platform());
}

#[test]
fn show_touch_controls_frontmatter_and_conf_precedence() {
    let fm = frontmatter_partial("-- show_touch_controls = android\n", false);
    assert_eq!(
        fm.show_touch_controls,
        Some(TouchControls {
            platforms: TouchPlatforms::ANDROID,
            detect: false,
        })
    );
    let conf = conf_partial("show_touch_controls = web\n", false);
    let c = combine(None, conf, fm, false);
    // frontmatter > conf, same as every other key.
    assert_eq!(c.show_touch_controls.platforms, TouchPlatforms::ANDROID);
}

// ==================== fixed_update (v4.5) ====================

#[test]
fn fixed_update_accepts_fraction_syntax() {
    let p = conf_partial("fixed_update = 1/60\n", true);
    let v = p.fixed_update.unwrap();
    assert!((v - 1.0 / 60.0).abs() < 1e-6, "1/60 = {v}");
    let p = conf_partial("fixed_update = 1/30\n", true);
    assert!((p.fixed_update.unwrap() - 1.0 / 30.0).abs() < 1e-6);
}

#[test]
fn fixed_update_accepts_decimal_seconds() {
    let p = conf_partial("fixed_update = 0.016666\n", true);
    assert!((p.fixed_update.unwrap() - 0.016666).abs() < 1e-9);
}

#[test]
fn fixed_update_tolerates_spaces_around_the_fraction() {
    let p = conf_partial("fixed_update = 1 / 60\n", true);
    assert!((p.fixed_update.unwrap() - 1.0 / 60.0).abs() < 1e-6);
}

#[test]
fn fixed_update_rejects_bad_values() {
    // Zero, negative, non-numeric, and zero denominators all drop to None
    // (conf warns; frontmatter stays quiet).
    for bad in ["0", "-1/60", "abc", "1/0", "1/", "0.5/0.25x"] {
        let p = conf_partial(&format!("fixed_update = {bad}\n"), true);
        assert_eq!(p.fixed_update, None, "case '{bad}'");
    }
}

#[test]
fn fixed_update_parses_from_frontmatter_too() {
    let p = frontmatter_partial("-- fixed_update = 1/60\n\nfunction _init() end\n", false);
    assert!((p.fixed_update.unwrap() - 1.0 / 60.0).abs() < 1e-6);
    // Unset stays None: the default-None regression gate.
    let p = frontmatter_partial("-- name = demo\n", false);
    assert_eq!(p.fixed_update, None);
}

#[test]
fn fixed_update_merge_respects_precedence() {
    // frontmatter > conf.
    let fm = frontmatter_partial("-- fixed_update = 1/120\n", false);
    let conf = conf_partial("fixed_update = 1/60\n", false);
    let c = combine(None, conf, fm, false);
    assert!((c.fixed_update.unwrap() - 1.0 / 120.0).abs() < 1e-6);
    // Unset everywhere = None (the variable-dt default).
    let c = combine(None, Partial::default(), Partial::default(), false);
    assert_eq!(c.fixed_update, None);
}

// ── v3.3.6: bind_<action> default-binding rows ──────────────────────────────

#[test]
fn bind_rows_parse_tokens_in_order() {
    let p = conf_partial("bind_btn3 = KEY_LSHIFT, KEY_U\n", false);
    let rows = p.bindings.expect("bind rows parsed");
    let btn3 = rows[6].as_ref().expect("btn3 row set");
    assert_eq!(btn3, &["KEY_LSHIFT".to_string(), "KEY_U".to_string()]);
    // Every other row stays None.
    for (i, row) in rows.iter().enumerate() {
        if i != 6 {
            assert!(row.is_none(), "row {i} unexpectedly set");
        }
    }
}

#[test]
fn bind_rows_parse_every_action_name() {
    let text = "bind_left = KEY_A\nbind_right = KEY_D\nbind_up = KEY_W\nbind_down = KEY_S\n\
                bind_btn1 = KEY_J\nbind_btn2 = KEY_K\nbind_btn3 = KEY_LSHIFT, KEY_U\n\
                bind_btn4 = KEY_H\nbind_btn5 = KEY_Q\nbind_btn6 = KEY_E\nbind_start = KEY_P\n";
    let p = conf_partial(text, false);
    let rows = p.bindings.expect("rows parsed");
    for (i, row) in rows.iter().enumerate() {
        assert!(row.is_some(), "action row {} (index {i}) missing", i + 1);
    }
    assert_eq!(rows[6].as_ref().unwrap().len(), 2);
}

#[test]
fn bind_rows_reject_unknown_action_and_empty_tokens() {
    // Unknown action name: no rows materialize.
    let p = conf_partial("bind_blast = KEY_A\n", false);
    assert!(p.bindings.is_none(), "unknown action must not create rows");
    // Valid name with an empty value falls through apply_pair's empty guard.
    let p = conf_partial("bind_left =\n", false);
    assert!(p.bindings.is_none(), "empty value must not create rows");
}

#[test]
fn bind_rows_merge_row_wise_across_sources() {
    // A frontmatter row must not erase a usagi.conf row: the merge overlays
    // row by row (frontmatter wins its own rows only).
    let conf = conf_partial("bind_left = KEY_A\nbind_btn3 = KEY_LSHIFT\n", false);
    let fm = frontmatter_partial("-- bind_btn3 = KEY_B\n", false);
    let c = combine(None, conf, fm, false);
    assert_eq!(
        c.bindings[0].as_ref().unwrap(),
        &["KEY_A".to_string()],
        "conf row survives a different frontmatter row"
    );
    assert_eq!(
        c.bindings[6].as_ref().unwrap(),
        &["KEY_B".to_string()],
        "frontmatter row wins its own row"
    );
}

#[test]
fn bind_rows_default_config_keeps_eleven_none_rows() {
    let p = conf_partial("name = x\n", false);
    assert!(p.bindings.is_none());
    let c = combine(None, p, Partial::default(), false);
    assert_eq!(c.bindings.len(), 11);
    assert!(c.bindings.iter().all(|r| r.is_none()));
}
