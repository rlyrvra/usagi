//! pause/tests/settings_menu.rs (v1.0)
//!
//! Left/right stepping on Music, Fullscreen and Rotation rows. Each call reads
//! the unchanged `Settings` because the harness never applies emitted actions.
//! 3 tests.

use super::*;
use crate::pause::settings_menu::{
    SETTINGS_ITEM_FULLSCREEN, SETTINGS_ITEM_MUSIC, SETTINGS_ITEM_ROTATION,
};

fn left() -> MenuInputs {
    MenuInputs {
        left: true,
        ..Default::default()
    }
}

fn right() -> MenuInputs {
    MenuInputs {
        right: true,
        ..Default::default()
    }
}

#[test]
fn left_right_on_music_emits_set_music_volume() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    enter_settings_at(&mut m, &s, &k, SETTINGS_ITEM_MUSIC);

    // Default is 1.0: right clamps, left steps down to 0.8.
    match step(&mut m, &s, &k, right()) {
        Some(PauseAction::SetMusicVolume(v)) => assert!((v - 1.0).abs() < 1e-5),
        other => panic!("expected SetMusicVolume, got {other:?}"),
    }
    match step(&mut m, &s, &k, left()) {
        Some(PauseAction::SetMusicVolume(v)) => assert!((v - 0.8).abs() < 1e-5),
        other => panic!("expected SetMusicVolume, got {other:?}"),
    }
}

#[test]
fn left_right_on_fullscreen_emits_toggle() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    enter_settings_at(&mut m, &s, &k, SETTINGS_ITEM_FULLSCREEN);
    assert_eq!(
        step(&mut m, &s, &k, right()),
        Some(PauseAction::ToggleFullscreen)
    );
    assert_eq!(
        step(&mut m, &s, &k, left()),
        Some(PauseAction::ToggleFullscreen)
    );
    assert_eq!(
        step(&mut m, &s, &k, btn1()),
        Some(PauseAction::ToggleFullscreen)
    );
}

#[test]
fn left_right_on_rotation_steps_degrees() {
    let mut m = PauseMenu::new();
    let s = Settings::default(); // rotation 0
    let k = Keymap::default();
    enter_settings_at(&mut m, &s, &k, SETTINGS_ITEM_ROTATION);
    assert_eq!(
        step(&mut m, &s, &k, right()),
        Some(PauseAction::SetRotation(90))
    );
    assert_eq!(
        step(&mut m, &s, &k, left()),
        Some(PauseAction::SetRotation(270))
    );
    assert_eq!(
        step(&mut m, &s, &k, btn1()),
        Some(PauseAction::SetRotation(90))
    );
}
