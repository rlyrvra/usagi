//! session/reload.rs (v2.0)
//!
//! Dev-mode asset reload, driven by `reload_watcher` events rather than mtime
//! polling. One drain per frame; flags gate which libraries reload. A `.lua`
//! or `data/` event re-execs the entry chunk without `_init` (F5 is the
//! full-VM reset). Asset libraries keep their internal `reload_if_changed`
//! check as a safety net — notify is the gate, the library's manifest diff
//! decides whether bytes actually changed.
//!
//! A failed script reload keeps the previous callbacks running so a
//! half-saved file can't kill the session.
//!
//! Web: `maybe_reload_assets` is a no-op (bundle backends have no filesystem
//! and `Session::reload` is false there anyway).

use super::Session;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use super::helpers::load_palette_from_vfs;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use crate::core::assets::{clear_user_modules, load_script};

impl Session {
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    pub(super) fn maybe_reload_assets(&mut self) {
        let Some(watcher) = self.reload_watcher.as_ref() else {
            return;
        };
        let flags = watcher.drain();
        if !flags.any() {
            return;
        }
        if flags.lua || flags.data {
            if let Err(e) = clear_user_modules(&self.lua, self.vfs.as_ref()) {
                crate::msg::err!("clear_user_modules: {e}");
            }
            match load_script(&self.lua, self.vfs.as_ref()) {
                Ok(()) => {
                    let cause = if flags.lua { "" } else { " (data/)" };
                    crate::msg::info!(
                        "reloaded {} & required dependents{cause}",
                        self.vfs.script_name()
                    );
                    self.update = self.lua.globals().get("_update").ok();
                    self.draw = self.lua.globals().get("_draw").ok();
                    self.last_error = None;
                }
                Err(e) => {
                    let msg = format!("reload: {}", e);
                    crate::msg::err!("{}", msg);
                    self.last_error = Some(msg);
                }
            }
        }
        if flags.sprites_png
            && self.sprites.borrow_mut().reload_if_changed(
                &mut self.rl,
                &self.thread,
                self.vfs.as_ref(),
            )
        {
            crate::msg::info!("reloaded sprites.png");
        }
        if flags.sprites_dir
            && self.images.borrow_mut().reload_if_changed(
                &mut self.rl,
                &self.thread,
                self.vfs.as_ref(),
            )
        {
            crate::msg::info!(
                "reloaded sprites/ ({} image(s))",
                self.images.borrow().len()
            );
        }
        if flags.palette {
            if self.vfs.palette_mtime().is_some() {
                load_palette_from_vfs(self.vfs.as_ref());
            } else {
                crate::core::palette::set_active(crate::core::palette::Palette::pico8());
                crate::msg::info!("palette.png removed, restoring default palette");
            }
            // Every cached recolored copy was built from the old palette's RGBs.
            self.recolor.borrow_mut().clear();
        }
        if flags.sfx
            && let Some(a) = self.audio
            && self
                .sfx
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded sfx ({} sound(s))", self.sfx.borrow().len());
        }
        if flags.music
            && let Some(a) = self.audio
            && self
                .music
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded music ({} track(s))", self.music.borrow().len());
        }
        if flags.shaders
            && self.shader.borrow_mut().reload_if_changed(
                &mut self.rl,
                &self.thread,
                self.vfs.as_ref(),
            )
        {
            crate::msg::info!("reloaded shader");
        }
    }

    #[cfg(target_os = "emscripten")]
    pub(super) fn maybe_reload_assets(&mut self) {
        // No filesystem watch on web; `Session::reload` is false there.
    }
}
