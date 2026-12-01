//! features/pause/key_config.rs (v3.0)
//!
//! Sequential keyboard capture, Pico-8 style: one action highlighted, the next
//! supported keypress binds it. Captures stage into a clone of the live keymap;
//! only completion emits `PauseAction::SetKeymap`, so the session writes once.
//!
//! Gestures: Backspace undoes the previous capture (no-op at action 0); Delete
//! resets every override and exits; Esc cancels without persisting (handled
//! centrally as the climb gesture).
//!
//! Bindings are exclusive: a key already claimed by another slot is rejected
//! and the player stays on the current action.

use super::PauseMenu;
use super::View;
use super::inputs::{KeyConfigInputs, MenuInputs};
use super::{ACTION_COUNT, PauseAction};
use crate::input::ACTION_NAMES;
use crate::keymap::{self, Keymap};
use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

#[derive(Debug, Clone)]
pub(super) struct KeyConfigState {
    pub staging: Keymap,
    /// Index (0..ACTION_COUNT) of the action currently awaiting a key.
    pub action_index: usize,
}

/// Keys capture refuses to bind: menu controls, the reset/undo gestures, and
/// keys with system meaning.
pub(super) fn is_reserved_key(k: KeyboardKey) -> bool {
    matches!(
        k,
        KeyboardKey::KEY_ESCAPE
            | KeyboardKey::KEY_ENTER
            | KeyboardKey::KEY_DELETE
            | KeyboardKey::KEY_BACKSPACE
            | KeyboardKey::KEY_LEFT_SHIFT
            | KeyboardKey::KEY_RIGHT_SHIFT
            | KeyboardKey::KEY_LEFT_CONTROL
            | KeyboardKey::KEY_RIGHT_CONTROL
            | KeyboardKey::KEY_LEFT_ALT
            | KeyboardKey::KEY_RIGHT_ALT
            | KeyboardKey::KEY_LEFT_SUPER
            | KeyboardKey::KEY_RIGHT_SUPER
            | KeyboardKey::KEY_F1
            | KeyboardKey::KEY_F2
            | KeyboardKey::KEY_F3
            | KeyboardKey::KEY_F4
            | KeyboardKey::KEY_F5
            | KeyboardKey::KEY_F6
            | KeyboardKey::KEY_F7
            | KeyboardKey::KEY_F8
            | KeyboardKey::KEY_F9
            | KeyboardKey::KEY_F10
            | KeyboardKey::KEY_F11
            | KeyboardKey::KEY_F12
    )
}

impl PauseMenu {
    pub(super) fn handle_key_config(
        &mut self,
        _inputs: MenuInputs,
        kc: KeyConfigInputs,
    ) -> Option<PauseAction> {
        if kc.delete {
            self.view = View::InputTester;
            self.key_config = None;
            return Some(PauseAction::SetKeymap(Keymap::default()));
        }

        if kc.backspace {
            if let Some(state) = self.key_config.as_mut()
                && state.action_index > 0
            {
                state.action_index -= 1;
                state.staging.overrides[state.action_index] = None;
            }
            return None;
        }

        let key = kc.captured_key?;
        let state = self.key_config.as_mut()?;
        if state.action_index >= ACTION_COUNT {
            return None;
        }

        let already_used = state
            .staging
            .overrides
            .iter()
            .enumerate()
            .any(|(i, slot)| i != state.action_index && *slot == Some(key));
        if already_used {
            return None;
        }

        state.staging.overrides[state.action_index] = Some(key);
        state.action_index += 1;

        if state.action_index >= ACTION_COUNT {
            // Land on the Tester so the new bindings can be verified live.
            let staged = state.staging.clone();
            self.view = View::InputTester;
            self.key_config = None;
            return Some(PauseAction::SetKeymap(staged));
        }
        None
    }

    pub(super) fn draw_key_config<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        mut y: f32,
        res: crate::config::Resolution,
    ) {
        let size = crate::font::MONOGRAM_SIZE as f32;
        let line_h = size + 2.0;
        let color = palette::engine_color(Pal::White);

        let Some(state) = self.key_config.as_ref() else {
            // Defensive: a desynced state shows a message, not a blank pane.
            d.draw_text_ex(
                font,
                "(no capture in progress)",
                Vector2::new(32.0, y),
                size,
                0.0,
                color,
            );
            return;
        };

        let prompt = if state.action_index < ACTION_COUNT {
            format!("Press key for: {}", ACTION_NAMES[state.action_index])
        } else {
            "Capture complete".to_string()
        };
        let prompt_m = font.measure_text(&prompt, size, 0.0);
        let prompt_x = ((res.w - prompt_m.x) * 0.5).round();
        d.draw_text_ex(font, &prompt, Vector2::new(prompt_x, y), size, 0.0, color);
        y += line_h * 1.5;

        let entries: Vec<(usize, &'static str, &'static str)> = ACTION_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let label = state
                    .staging
                    .overrides
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(keymap::key_label)
                    .unwrap_or("--");
                (i, *name, label)
            })
            .collect();
        let widest = entries
            .iter()
            .map(|(_, name, label)| font.measure_text(&format!("{name}: {label}"), size, 0.0).x)
            .fold(0.0_f32, f32::max);
        let item_x = ((res.w - widest) * 0.5).round();

        for (i, name, label) in entries {
            let line = format!("{name}: {label}");
            if i == state.action_index {
                d.draw_rectangle(
                    item_x as i32 - 4,
                    y as i32 - 1,
                    widest as i32 + 8,
                    line_h as i32,
                    palette::engine_color(Pal::White).alpha(0.25),
                );
            }
            d.draw_text_ex(font, &line, Vector2::new(item_x, y), size, 0.0, color);
            y += line_h;
        }

        // One line at default width; stacked at narrow widths so the gestures
        // stay readable instead of clipping off-screen.
        let one_liner = "ESC CANCEL  -  BKSP UNDO  -  DEL RESET";
        let one_liner_w = font.measure_text(one_liner, size, 0.0).x;
        let margin = 8.0;
        if one_liner_w + margin * 2.0 <= res.w {
            let footer_x = ((res.w - one_liner_w) * 0.5).round();
            let footer_y = res.h - size - 8.0;
            d.draw_text_ex(
                font,
                one_liner,
                Vector2::new(footer_x, footer_y),
                size,
                0.0,
                color,
            );
        } else {
            let lines = ["ESC CANCEL", "BKSP UNDO", "DEL RESET"];
            let stacked_h = size * lines.len() as f32 + 2.0 * (lines.len() - 1) as f32;
            let mut fy = res.h - stacked_h - 4.0;
            for line in lines {
                let m = font.measure_text(line, size, 0.0);
                let fx = ((res.w - m.x) * 0.5).round();
                d.draw_text_ex(font, line, Vector2::new(fx, fy), size, 0.0, color);
                fy += size + 2.0;
            }
        }
    }
}

#[cfg(test)]
mod tests;
