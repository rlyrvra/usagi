//! session/actions.rs (v1.1)
//!
//! Applies `PauseAction`s — the only place pause-menu side effects land. The
//! menu is a pure transition; settings writes, audio, fullscreen, reset, save
//! clear, keymap/pad persistence, menu callbacks, and quit all apply here,
//! beside the matching hotkey handlers.

use super::Session;
use crate::features::pause::PauseAction;

impl Session {
    pub(super) fn apply_pause_action(&mut self, action: PauseAction) {
        match action {
            PauseAction::Resume => {}
            PauseAction::SetMusicVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.settings.music_volume = v;
                self.music.borrow_mut().set_volume(v);
                if let Err(e) =
                    crate::core::persistence::settings::write(&self.game_id, &self.settings)
                {
                    crate::msg::err!("settings write failed: {e}");
                }
            }
            PauseAction::SetSfxVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.settings.sfx_volume = v;
                self.sfx.borrow_mut().set_volume(v);
                if let Err(e) =
                    crate::core::persistence::settings::write(&self.game_id, &self.settings)
                {
                    crate::msg::err!("settings write failed: {e}");
                }
            }
            PauseAction::ToggleFullscreen => {
                self.toggle_fullscreen();
            }
            PauseAction::SetRotation(deg) => {
                // Normalize defensively; render/input read settings.rotation directly.
                self.settings.rotation =
                    crate::core::persistence::settings::normalize_rotation(deg as i32);
                if let Err(e) =
                    crate::core::persistence::settings::write(&self.game_id, &self.settings)
                {
                    crate::msg::err!("settings write failed: {e}");
                }
            }
            PauseAction::ResetGame => {
                self.reset_game();
            }
            PauseAction::ClearSave => {
                match crate::core::persistence::save::clear_save(&self.game_id, None) {
                    Ok(()) => crate::msg::info!("save data cleared"),
                    Err(e) => crate::msg::err!("save clear failed: {e}"),
                }
            }
            PauseAction::SetKeymap(km) => {
                self.keymap = km;
                if let Err(e) = crate::core::persistence::keymap::write(&self.game_id, &self.keymap)
                {
                    crate::msg::err!("keymap write failed: {e}");
                }
            }
            PauseAction::SetGamepadMap(pm) => {
                self.pad_map = pm;
                if let Err(e) =
                    crate::core::persistence::pad_map::write(&self.game_id, &self.pad_map)
                {
                    crate::msg::err!("pad_map write failed: {e}");
                }
            }
            PauseAction::FireMenuItem(idx) => {
                self.fire_menu_item(idx);
            }
            PauseAction::Quit => {
                self.should_quit = true;
            }
        }
    }
}
