//! pause/tests/mod.rs (v1.0)
//!
//! Shared harness for the pause state machine. Every helper drives
//! `PauseMenu::update_with` directly, so no raylib handle or window is needed.
//!
//! Scene-specific tests and their navigation helpers live in the sibling
//! modules. 33 tests total: navigation 6, settings_menu 3, confirm_clear 3,
//! input_menu 2, key_config 7, pad_config 9, menu_items 3.

mod confirm_clear;
mod input_menu;
mod key_config;
mod menu_items;
mod navigation;
mod pad_config;
mod settings_menu;

use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use crate::pause::settings_menu::SETTINGS_ITEM_INPUT;
use crate::pause::top::{item_clear, item_settings};
use crate::pause::{
    CaptureInputs, KeyConfigInputs, Maps, MenuInputs, PadConfigInputs, PauseAction, PauseFrame,
    PauseMenu, View,
};
use crate::settings::Settings;
use sola_raylib::prelude::*;

// Row indices for the common case of no registered menu items. Tests that
// exercise menu items compute offsets from the per-call count instead.
fn item_settings_0() -> usize {
    item_settings(0)
}

fn item_clear_0() -> usize {
    item_clear(0)
}

fn toggle() -> MenuInputs {
    MenuInputs {
        toggle: true,
        ..Default::default()
    }
}

fn down() -> MenuInputs {
    MenuInputs {
        down: true,
        ..Default::default()
    }
}

fn up() -> MenuInputs {
    MenuInputs {
        up: true,
        ..Default::default()
    }
}

fn btn1() -> MenuInputs {
    MenuInputs {
        btn1: true,
        ..Default::default()
    }
}

fn btn2() -> MenuInputs {
    MenuInputs {
        btn2: true,
        ..Default::default()
    }
}

/// Gamepad Start. `read_inputs` folds Start into `toggle`, and also surfaces
/// `start_press` so PadConfig can claim it as the reset gesture.
fn start() -> MenuInputs {
    MenuInputs {
        toggle: true,
        start_press: true,
        ..Default::default()
    }
}

fn frame<'a>(
    s: &'a Settings,
    k: &'a Keymap,
    p: &'a PadMap,
    menu_items: &'a [String],
) -> PauseFrame<'a> {
    PauseFrame {
        settings: s,
        maps: Maps {
            keymap: k,
            pad_map: p,
        },
        menu_items,
    }
}

fn step(m: &mut PauseMenu, s: &Settings, k: &Keymap, inputs: MenuInputs) -> Option<PauseAction> {
    let p = PadMap::default();
    m.update_with(
        inputs,
        frame(s, k, &p, &[]),
        CaptureInputs::default(),
        0.016,
    )
}

fn step_with_pad(
    m: &mut PauseMenu,
    s: &Settings,
    k: &Keymap,
    p: &PadMap,
    inputs: MenuInputs,
) -> Option<PauseAction> {
    m.update_with(inputs, frame(s, k, p, &[]), CaptureInputs::default(), 0.016)
}

/// Open, walk to Settings, enter it, walk to `target`, stop there.
fn enter_settings_at(m: &mut PauseMenu, s: &Settings, k: &Keymap, target: usize) {
    step(m, s, k, toggle());
    for _ in 0..item_settings_0() {
        step(m, s, k, down());
    }
    step(m, s, k, btn1());
    assert_eq!(m.view, View::SettingsMenu);
    for _ in 0..target {
        step(m, s, k, down());
    }
    assert_eq!(m.settings_menu_selected, target);
}

/// Top -> Settings -> Input -> InputMenu.
fn enter_input_menu(m: &mut PauseMenu, s: &Settings, k: &Keymap) {
    enter_settings_at(m, s, k, SETTINGS_ITEM_INPUT);
    step(m, s, k, btn1());
    assert_eq!(m.view, View::InputMenu);
}
