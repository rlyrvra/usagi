//! features/pause/top.rs (v3.0)
//!
//! Top pause view: Continue, [Lua menu items], Settings, Clear Save Data,
//! Reset Game, Quit. Side-effecting rows emit a `PauseAction`.
//!
//! Lua items from `usagi.menu_item` sit between Continue and Settings, so every
//! following row index shifts by the registration count. `resolve_row` maps a
//! selected index to a logical `TopRow` so the handler does no offset math.
//!
//! Quit is hidden on web: the emscripten main loop is browser-driven and cannot
//! exit, so the row would do nothing.

use super::PauseMenu;
use super::View;
use super::inputs::MenuInputs;
use super::{PauseAction, draw_indicator, item_x_for};
use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

#[cfg(not(target_os = "emscripten"))]
const STATIC_TOP_COUNT: usize = 5;
#[cfg(target_os = "emscripten")]
const STATIC_TOP_COUNT: usize = 4;

pub(super) fn top_count(menu_item_count: usize) -> usize {
    STATIC_TOP_COUNT + menu_item_count
}

pub(super) enum TopRow {
    Continue,
    MenuItem(usize),
    Settings,
    Clear,
    Reset,
    #[cfg(not(target_os = "emscripten"))]
    Quit,
}

fn resolve_row(selected: usize, menu_item_count: usize) -> Option<TopRow> {
    if selected == 0 {
        return Some(TopRow::Continue);
    }
    if selected <= menu_item_count {
        return Some(TopRow::MenuItem(selected - 1));
    }
    let after_menu = selected - menu_item_count - 1;
    match after_menu {
        0 => Some(TopRow::Settings),
        1 => Some(TopRow::Clear),
        2 => Some(TopRow::Reset),
        #[cfg(not(target_os = "emscripten"))]
        3 => Some(TopRow::Quit),
        _ => None,
    }
}

// Row-index helpers so tests can name intent instead of hardcoding offsets.
#[cfg(test)]
pub(super) fn item_settings(menu_item_count: usize) -> usize {
    1 + menu_item_count
}

#[cfg(test)]
pub(super) fn item_clear(menu_item_count: usize) -> usize {
    2 + menu_item_count
}

#[cfg(test)]
pub(super) fn item_reset(menu_item_count: usize) -> usize {
    3 + menu_item_count
}

#[cfg(all(test, not(target_os = "emscripten")))]
pub(super) fn item_quit(menu_item_count: usize) -> usize {
    4 + menu_item_count
}

impl PauseMenu {
    pub(super) fn handle_top(
        &mut self,
        inputs: MenuInputs,
        menu_items: &[String],
    ) -> Option<PauseAction> {
        let total = top_count(menu_items.len());

        if inputs.btn2 {
            self.close();
            return Some(PauseAction::Resume);
        }
        if inputs.up {
            self.top_selected = if self.top_selected == 0 {
                total - 1
            } else {
                self.top_selected - 1
            };
        }
        if inputs.down {
            self.top_selected = (self.top_selected + 1) % total;
        }
        if inputs.btn1 {
            let row = resolve_row(self.top_selected, menu_items.len())?;
            return match row {
                TopRow::Continue => {
                    self.close();
                    Some(PauseAction::Resume)
                }
                TopRow::MenuItem(idx) => Some(PauseAction::FireMenuItem(idx)),
                TopRow::Settings => {
                    self.view = View::SettingsMenu;
                    self.settings_menu_selected = 0;
                    None
                }
                TopRow::Clear => {
                    self.view = View::ConfirmClearSave;
                    self.confirm_selected = 0;
                    None
                }
                TopRow::Reset => {
                    self.close();
                    Some(PauseAction::ResetGame)
                }
                #[cfg(not(target_os = "emscripten"))]
                TopRow::Quit => Some(PauseAction::Quit),
            };
        }
        None
    }

    pub(super) fn draw_top<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        menu_items: &[String],
        mut y: f32,
        res: crate::config::Resolution,
    ) {
        let size = crate::font::MONOGRAM_SIZE as f32;
        let line_h = size + 4.0;
        let item_x = item_x_for(res);

        let mut labels: Vec<&str> = Vec::with_capacity(top_count(menu_items.len()));
        labels.push("Continue");
        for item in menu_items {
            labels.push(item.as_str());
        }
        labels.push("Settings");
        labels.push("Clear Save Data");
        labels.push("Reset Game");
        if cfg!(not(target_os = "emscripten")) {
            labels.push("Quit");
        }
        debug_assert_eq!(labels.len(), top_count(menu_items.len()));

        for (i, text) in labels.iter().enumerate() {
            d.draw_text_ex(
                font,
                text,
                Vector2::new(item_x, y),
                size,
                0.0,
                palette::engine_color(Pal::White),
            );
            if i == self.top_selected {
                draw_indicator(d, self.time, item_x, y + size * 0.5);
            }
            y += line_h;
        }
    }
}

#[cfg(test)]
mod tests;
