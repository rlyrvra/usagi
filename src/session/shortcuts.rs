//! session/shortcuts.rs (v1.0)
//!
//! Global hotkeys and the fullscreen state machine, applied at frame start
//! where `&mut RaylibHandle` is free of the texture-mode borrow.
//!
//! Keys: Alt+Enter fullscreen, ~ FPS overlay, F5/Ctrl+R/Cmd+R hard reset,
//! Shift+Esc quit (dev only), Shift+M mute both channels, F9/Cmd+G save the
//! GIF ring, F8/Cmd+F screenshot. Reset works in both `run` and `dev`; quit
//! and capture are dev-gated.
//!
//! Fullscreen has two writers — these hotkeys and the Lua mirror cell — and
//! both land in `toggle_fullscreen`, which keeps `fullscreen_state` aligned
//! with `settings.fullscreen` so `apply_lua_fullscreen_request` can't
//! double-flip. On web the toggle routes through the browser Fullscreen API:
//! raylib's desktop calls no-op under emscripten, and the browser requires a
//! user-gesture call stack, which both call sites have.

use super::Session;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use crate::features::capture::save_screenshot;
use sola_raylib::prelude::*;

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    // Defined by `web/usagi_fullscreen.js`, linked via `--js-library`.
    fn usagi_fullscreen_toggle();
}

impl Session {
    /// Flips fullscreen and persists, keeping the Lua mirror aligned with the
    /// source of truth so a later reconcile pass doesn't flip it back.
    pub(super) fn toggle_fullscreen(&mut self) {
        #[cfg(target_os = "emscripten")]
        unsafe {
            usagi_fullscreen_toggle();
        }
        #[cfg(not(target_os = "emscripten"))]
        self.rl.toggle_borderless_windowed();
        self.settings.fullscreen = !self.settings.fullscreen;
        self.fullscreen_state.set(self.settings.fullscreen);
        if let Err(e) = crate::core::persistence::settings::write(&self.game_id, &self.settings) {
            crate::msg::err!("settings write failed: {e}");
        }
    }

    /// Reconciles a Lua `usagi.toggle_fullscreen` request with the window. The
    /// closure only mutates the mirror cell; the real flip happens here.
    /// Multiple Lua toggles in one frame cancel out — the mirror holds the
    /// final prediction.
    pub(super) fn apply_lua_fullscreen_request(&mut self) {
        if self.fullscreen_state.get() != self.settings.fullscreen {
            self.toggle_fullscreen();
        }
    }

    pub(super) fn handle_global_shortcuts(&mut self) {
        if self.rl.is_key_pressed(KeyboardKey::KEY_ENTER)
            && (self.rl.is_key_down(KeyboardKey::KEY_LEFT_ALT)
                || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_ALT))
        {
            self.toggle_fullscreen();
        }
        if self.rl.is_key_pressed(KeyboardKey::KEY_GRAVE) {
            // The `~` debug cycle (P2.9): off -> FPS -> profiler -> off.
            self.debug_overlay = match self.debug_overlay {
                super::DebugOverlay::Off => super::DebugOverlay::Fps,
                super::DebugOverlay::Fps => super::DebugOverlay::Profiler,
                super::DebugOverlay::Profiler => super::DebugOverlay::Off,
            };
            // The profiler samples whenever it is visible, without the env var.
            self.diag
                .set_enabled(self.debug_overlay == super::DebugOverlay::Profiler);
        }
        // Console toggle (P2.4): Ctrl + the configured key, so a plain key
        // never collides with game bindings. Dev builds only (the toggle is
        // the dev gate; the module exists everywhere for the shared print
        // buffer).
        if self.dev
            && self.console_key_code > 0
            && self
                .input_bridge
                .state
                .get()
                .key_pressed(self.console_key_code)
            && (self.rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
                || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL))
        {
            self.console.borrow_mut().toggle();
        }
        // Caps Lock counts as ctrl: users remap caps to ctrl at the OS level,
        // but raylib/GLFW often sees the raw scancode and misses the remap.
        let ctrl_held = self.rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL)
            || self.rl.is_key_down(KeyboardKey::KEY_CAPS_LOCK);
        let super_held = self.rl.is_key_down(KeyboardKey::KEY_LEFT_SUPER)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_SUPER);
        let reset = self.rl.is_key_pressed(KeyboardKey::KEY_F5)
            || (self.rl.is_key_pressed(KeyboardKey::KEY_R) && (ctrl_held || super_held));
        if reset {
            self.reset_game();
        }
        let shift = self.rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
        if self.dev && shift && self.rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
            self.should_quit = true;
        }
        // Shift gates the mute so games can bind plain `M` to gameplay.
        if self.rl.is_key_pressed(KeyboardKey::KEY_M) && shift && self.audio.is_some() {
            let any_audible = self.settings.music_volume > 0.0 || self.settings.sfx_volume > 0.0;
            let (m, s) = if any_audible {
                (0.0, 0.0)
            } else {
                (
                    crate::core::persistence::settings::DEFAULT_MUSIC_VOLUME,
                    crate::core::persistence::settings::DEFAULT_SFX_VOLUME,
                )
            };
            self.settings.music_volume = m;
            self.settings.sfx_volume = s;
            self.music.borrow_mut().set_volume(m);
            self.sfx.borrow_mut().set_volume(s);
            if let Err(e) = crate::core::persistence::settings::write(&self.game_id, &self.settings)
            {
                crate::msg::err!("settings write failed: {e}");
            }
            crate::msg::err!("music: {m:.2}, sfx: {s:.2}");
        }
        // GIF recorder + F8 screenshot live in features::capture with the
        // same desktop-only gate as the Session fields they use.
        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        {
            let mod_just_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_LEFT_SUPER)
                || self.rl.is_key_pressed(KeyboardKey::KEY_RIGHT_SUPER)
                || self.rl.is_key_pressed(KeyboardKey::KEY_LEFT_CONTROL)
                || self.rl.is_key_pressed(KeyboardKey::KEY_RIGHT_CONTROL);
            let mod_held = ctrl_held || super_held;
            let g_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_G);
            let g_down = self.rl.is_key_down(KeyboardKey::KEY_G);
            let cmd_g = (g_pressed && mod_held) || (mod_just_pressed && g_down);
            // No toggle: recording is always on, the hotkey is the save trigger.
            if (self.rl.is_key_pressed(KeyboardKey::KEY_F9) || cmd_g) && self.is_recorder_enabled()
            {
                match self.recorder.save(&self.captures_dir, &self.capture_prefix) {
                    Ok(Some(path)) => crate::msg::info!("recording: writing {}", path.display()),
                    Ok(None) => {}
                    Err(e) => crate::msg::err!("recorder save failed: {e}"),
                }
            }
            let f_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_F);
            let f_down = self.rl.is_key_down(KeyboardKey::KEY_F);
            let cmd_f = (f_pressed && mod_held) || (mod_just_pressed && f_down);
            let take_shot = self.rl.is_key_pressed(KeyboardKey::KEY_F8) || cmd_f;
            if take_shot
                && let Err(e) = save_screenshot(
                    &self.rt,
                    &self.captures_dir,
                    &self.capture_prefix,
                    self.config.resolution,
                )
            {
                crate::msg::err!("screenshot failed: {e}");
            }
        }
    }
}
