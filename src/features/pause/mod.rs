//! features/pause/mod.rs (v3.2)
//!
//! Engine pause overlay: a pure state machine over bundled inputs. Scenes live
//! in sibling modules; this file owns the public surface, `View` dispatch, and
//! the shared chrome (dim, border, title, indicator, hint footer).
//!
//! Scene map: Top -> SettingsMenu -> InputMenu -> {InputTester, KeyConfig,
//! PadConfig}; Top -> ConfirmClearSave.
//!
//! Invariants:
//! - No side effects here. Settings writes, fullscreen, reset, save clear,
//!   keymap/pad persistence, menu callbacks and quit are emitted as
//!   `PauseAction` and applied by `Session::apply_pause_action`.
//! - Toggle (Esc / P / gamepad Start) climbs exactly one level. Enter is
//!   asymmetric: opens when closed, folds into `btn1` when open.
//! - PadConfig claims `start_press` as its reset gesture *before* the central
//!   toggle dispatcher, because `read_inputs` folds Start into `toggle` too.
//! - Capture views drain raw keys/buttons only while they are the active view.
//! - `ACTION_COUNT` must move together with `keymap::ACTION_COUNT` and
//!   `input::ACTION_NAMES`.

mod confirm_clear;
mod input_menu;
mod input_tester;
mod inputs;
mod key_config;
mod pad_config;
mod settings_menu;
mod top;
mod volume;

use crate::input::{AxisEdgeTracker, GamepadFamily, VirtualActions};
use crate::keymap::{self, Keymap};
use crate::pad_map::PadMap;
use crate::palette;
use crate::palette::Pal;
use inputs::{
    CaptureInputs, KeyConfigInputs, MenuInputs, PadConfigInputs, first_bindable_button_pressed,
    gamepad_select_pressed, read_inputs, snapshot_tester,
};
pub use inputs::{Maps, PauseFrame};
use key_config::{KeyConfigState, is_reserved_key};
use sola_raylib::prelude::*;

/// Number of abstract input actions (LEFT..BTN6 plus START). Sizes the Tester
/// snapshot and the Key Config capture loop. Must match `keymap::ACTION_COUNT`
/// and `input::ACTION_NAMES`.
pub(crate) const ACTION_COUNT: usize = 11;

/// Transitions emitted by the menu and applied by the session. Anything
/// touching the session, audio, or disk goes through here.
#[derive(Debug, Clone, PartialEq)]
pub enum PauseAction {
    Resume,
    SetMusicVolume(f32),
    SetSfxVolume(f32),
    ToggleFullscreen,
    /// New display rotation in degrees clockwise (0/90/180/270).
    SetRotation(u16),
    ResetGame,
    ClearSave,
    SetKeymap(Keymap),
    SetGamepadMap(PadMap),
    /// Index into the menu-item label snapshot passed into `update` this frame.
    FireMenuItem(usize),
    /// Native-only: web hides the row, so the variant is never built there.
    #[cfg_attr(target_os = "emscripten", allow(dead_code))]
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Top,
    SettingsMenu,
    InputMenu,
    InputTester,
    KeyConfig,
    PadConfig,
    ConfirmClearSave,
}

/// In-flight Pad Config capture. Lives at the parent level so `pad_config.rs`
/// and the tests can both reach it.
#[derive(Debug, Clone)]
pub(crate) struct PadConfigState {
    pub staging: PadMap,
    /// Index into `pad_map::PAD_ACTIONS` of the action awaiting a button.
    pub action_index: usize,
}

pub struct PauseMenu {
    pub open: bool,
    last_open: bool,
    view: View,
    top_selected: usize,
    settings_menu_selected: usize,
    input_menu_selected: usize,
    confirm_selected: usize,
    /// Drives the active-item indicator's sin oscillation.
    time: f32,
    /// `action_down` snapshot so `draw` can light the Tester without raylib.
    tester_input: [bool; ACTION_COUNT],
    key_config: Option<KeyConfigState>,
    pad_config: Option<PadConfigState>,
}

impl PauseMenu {
    pub fn new() -> Self {
        Self {
            open: false,
            last_open: false,
            view: View::Top,
            top_selected: 0,
            settings_menu_selected: 0,
            input_menu_selected: 0,
            confirm_selected: 0,
            time: 0.0,
            tester_input: [false; ACTION_COUNT],
            key_config: None,
            pad_config: None,
        }
    }

    pub fn update(
        &mut self,
        rl: &mut RaylibHandle,
        frame: PauseFrame<'_>,
        axes: &AxisEdgeTracker,
        virtual_actions: VirtualActions,
        dt: f32,
    ) -> Option<PauseAction> {
        let capturing = matches!(self.view, View::KeyConfig | View::PadConfig);
        let menu_inputs = read_inputs(
            rl,
            frame.maps.keymap,
            frame.maps.pad_map,
            axes,
            self.open,
            capturing,
            virtual_actions,
        );
        self.tester_input = snapshot_tester(
            rl,
            frame.maps.keymap,
            frame.maps.pad_map,
            virtual_actions.down,
        );

        // Drain raylib's key queue only while capturing, so presses on other
        // views aren't silently consumed. Take the first supported key.
        let mut captured_key: Option<KeyboardKey> = None;
        if self.view == View::KeyConfig {
            while let Some(k) = rl.get_key_pressed() {
                if is_reserved_key(k) {
                    continue;
                }
                if keymap::key_label(k).is_some() {
                    captured_key = Some(k);
                    break;
                }
            }
        }
        let kc = KeyConfigInputs {
            captured_key,
            delete: rl.is_key_pressed(KeyboardKey::KEY_DELETE),
            backspace: rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE),
        };

        // Select on the pad is the gamepad-side undo, so a gamepad-only player
        // never has to reach for the keyboard.
        let mut captured_button: Option<GamepadButton> = None;
        let mut pad_select = false;
        if self.view == View::PadConfig {
            captured_button = first_bindable_button_pressed(rl);
            pad_select = gamepad_select_pressed(rl);
        }
        let pc = PadConfigInputs {
            captured_button,
            delete: rl.is_key_pressed(KeyboardKey::KEY_DELETE),
            backspace: rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE) || pad_select,
        };

        self.update_with(menu_inputs, frame, CaptureInputs { kc, pc }, dt)
    }

    /// Pure transition. Tests drive this without a raylib handle.
    fn update_with(
        &mut self,
        inputs: MenuInputs,
        frame: PauseFrame<'_>,
        cap: CaptureInputs,
        dt: f32,
    ) -> Option<PauseAction> {
        let PauseFrame {
            settings,
            maps,
            menu_items,
        } = frame;
        let CaptureInputs { kc, pc } = cap;

        self.last_open = self.open;
        self.time += dt;

        if !self.open {
            if inputs.toggle {
                self.open = true;
                self.view = View::Top;
                self.top_selected = 0;
                self.key_config = None;
                self.pad_config = None;
            }
            return None;
        }

        // Must precede the toggle dispatcher: `read_inputs` folds Start into
        // `toggle`, and PadConfig owns Start as its destructive reset. Esc / P
        // still cancel without resetting because `start_press` is pad-only.
        if inputs.start_press && self.view == View::PadConfig {
            self.view = View::InputTester;
            self.pad_config = None;
            return Some(PauseAction::SetGamepadMap(PadMap::default()));
        }

        if inputs.toggle {
            return match self.view {
                View::Top => {
                    self.close();
                    Some(PauseAction::Resume)
                }
                View::SettingsMenu => {
                    self.view = View::Top;
                    None
                }
                View::InputMenu => {
                    self.view = View::SettingsMenu;
                    None
                }
                View::InputTester => {
                    self.view = View::InputMenu;
                    None
                }
                View::KeyConfig => {
                    self.view = View::InputMenu;
                    self.key_config = None;
                    None
                }
                View::PadConfig => {
                    self.view = View::InputMenu;
                    self.pad_config = None;
                    None
                }
                View::ConfirmClearSave => {
                    self.view = View::Top;
                    None
                }
            };
        }

        match self.view {
            View::Top => self.handle_top(inputs, menu_items),
            View::SettingsMenu => self.handle_settings_menu(inputs, settings),
            View::InputMenu => self.handle_input_menu(inputs, maps.keymap, maps.pad_map),
            View::InputTester => self.handle_input_tester(inputs),
            View::KeyConfig => self.handle_key_config(inputs, kc),
            View::PadConfig => self.handle_pad_config(inputs, pc),
            View::ConfirmClearSave => self.handle_confirm_clear(inputs),
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.view = View::Top;
        self.key_config = None;
        self.pad_config = None;
    }

    pub fn just_opened(&self) -> bool {
        self.open && !self.last_open
    }

    pub fn just_closed(&self) -> bool {
        !self.open && self.last_open
    }

    pub fn draw<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        frame: PauseFrame<'_>,
        gamepad_family: GamepadFamily,
        last_source: crate::input::InputSource,
        res: crate::config::Resolution,
    ) {
        let PauseFrame {
            settings,
            maps,
            menu_items,
        } = frame;

        d.draw_rectangle(
            0,
            0,
            res.w as i32,
            res.h as i32,
            palette::engine_color(Pal::Black).alpha(0.8),
        );
        let border_padding = 4.0;
        d.draw_rectangle_lines_ex(
            Rectangle {
                x: border_padding,
                y: border_padding,
                width: res.w - border_padding * 2.0,
                height: res.h - border_padding * 2.0,
            },
            1.0,
            palette::engine_color(Pal::White),
        );

        let size = crate::font::MONOGRAM_SIZE as f32;
        let title = match self.view {
            View::Top => "PAUSED",
            View::SettingsMenu => "SETTINGS",
            View::InputMenu => "INPUT",
            View::InputTester => "INPUT TEST",
            View::KeyConfig => "KEYBOARD CONFIG",
            View::PadConfig => "GAMEPAD CONFIG",
            View::ConfirmClearSave => "CLEAR SAVE?",
        };
        let title_m = font.measure_text(title, size, 0.0);
        let title_x = ((res.w - title_m.x) * 0.5).round();
        let title_y = 16.0;
        d.draw_text_ex(
            font,
            title,
            Vector2::new(title_x, title_y),
            size,
            0.0,
            palette::engine_color(Pal::White),
        );

        let body_y = title_y + size + 8.0;
        match self.view {
            View::Top => self.draw_top(d, font, menu_items, body_y, res),
            View::SettingsMenu => self.draw_settings_menu(d, font, settings, body_y, res),
            View::InputMenu => self.draw_input_menu(d, font, body_y, res),
            View::InputTester => self.draw_input_tester(d, font, maps, gamepad_family, body_y, res),
            View::KeyConfig => self.draw_key_config(d, font, body_y, res),
            View::PadConfig => self.draw_pad_config(d, font, gamepad_family, body_y, res),
            View::ConfirmClearSave => self.draw_confirm_clear(d, font, body_y, res),
        }

        // On short games (128x128) the footer crowds the list, so hide it.
        if self.view == View::Top && res.h >= crate::config::Resolution::DEFAULT.h {
            draw_hint_footer(d, font, maps, gamepad_family, last_source, res);
        }
    }
}

/// Bottom-left confirm (BTN1) / cancel (BTN2) glyph hint.
fn draw_hint_footer<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    maps: Maps<'_>,
    family: GamepadFamily,
    source: crate::input::InputSource,
    res: crate::config::Resolution,
) {
    use crate::input::{ACTION_BTN1, ACTION_BTN2, mapping_for};
    let (Some(confirm), Some(cancel)) = (
        mapping_for(ACTION_BTN1, maps.keymap, maps.pad_map, source, family),
        mapping_for(ACTION_BTN2, maps.keymap, maps.pad_map, source, family),
    ) else {
        return;
    };
    let hint = format!("Confirm: {confirm} • Back: {cancel}");
    let size = crate::font::MONOGRAM_SIZE as f32;
    let x = item_x_for(res);
    let y = res.h - size - 10.0;
    d.draw_text_ex(
        font,
        &hint,
        Vector2::new(x, y),
        size,
        0.0,
        palette::engine_color(Pal::LightGray),
    );
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self::new()
    }
}

/// Left margin for vertical-list scenes. Proportional to game width with a
/// floor, so narrow resolutions neither clip the indicator nor the labels.
fn item_x_for(res: crate::config::Resolution) -> f32 {
    (res.w * 0.1).max(8.0).round()
}

/// Oscillating dot marking the selected row. Shared by every list-shaped scene.
fn draw_indicator<D: RaylibDraw>(d: &mut D, time: f32, item_x: f32, center_y: f32) {
    let amplitude = 1.5_f32;
    let speed = 6.0_f32;
    let osc = (time * speed).sin() * amplitude;
    let cx = item_x - 8.0 + osc;
    d.draw_circle(
        cx as i32,
        center_y as i32,
        2.0,
        palette::engine_color(Pal::White),
    );
}

#[cfg(test)]
mod tests;
