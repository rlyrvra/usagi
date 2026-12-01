//! session/reload.rs (v1.0)
//!
//! Dev-mode asset reload, one pass per frame. Two paths: a `.lua` or `data/`
//! mtime change clears user modules and re-execs the entry chunk (no `_init`;
//! F5 is the full-VM reset), while each asset library reloads independently.
//! A failed script reload keeps the previous callbacks running so a half-saved
//! file can't kill the session.

use super::Session;
use super::helpers::load_palette_from_vfs;
use crate::core::assets::{clear_user_modules, load_script};

impl Session {
    pub(super) fn maybe_reload_assets(&mut self) {
        let new_mtime = self.vfs.freshest_lua_mtime();
        let new_data_mtime = self.vfs.freshest_data_mtime();
        let lua_changed = new_mtime.is_some() && new_mtime != self.last_modified;
        let data_changed = new_data_mtime.is_some() && new_data_mtime != self.last_data_mtime;
        if lua_changed || data_changed {
            if let Err(e) = clear_user_modules(&self.lua, self.vfs.as_ref()) {
                crate::msg::err!("clear_user_modules: {e}");
            }
            match load_script(&self.lua, self.vfs.as_ref()) {
                Ok(()) => {
                    let cause = if lua_changed { "" } else { " (data/)" };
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
            // Cache the pre-reload values: a save landing during load_script
            // must bump the next freshest past these and re-trigger, not be
            // swallowed by a post-reload re-stat.
            self.last_modified = new_mtime;
            self.last_data_mtime = new_data_mtime;
        }
        if self.sprites.borrow_mut().reload_if_changed(
            &mut self.rl,
            &self.thread,
            self.vfs.as_ref(),
        ) {
            crate::msg::info!("reloaded sprites.png");
        }
        if self
            .images
            .borrow_mut()
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            crate::msg::info!(
                "reloaded sprites/ ({} image(s))",
                self.images.borrow().len()
            );
        }
        let new_palette_mtime = self.vfs.palette_mtime();
        if new_palette_mtime != self.palette_mtime {
            self.palette_mtime = new_palette_mtime;
            if new_palette_mtime.is_some() {
                load_palette_from_vfs(self.vfs.as_ref());
            } else {
                crate::core::palette::set_active(crate::core::palette::Palette::pico8());
                crate::msg::info!("palette.png removed, restoring default palette");
            }
            // Every cached recolored copy was built from the old palette's RGBs.
            self.recolor.borrow_mut().clear();
        }
        if let Some(a) = self.audio
            && self
                .sfx
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded sfx ({} sound(s))", self.sfx.borrow().len());
        }
        if let Some(a) = self.audio
            && self
                .music
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded music ({} track(s))", self.music.borrow().len());
        }
        if self
            .shader
            .borrow_mut()
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded shader");
        }
    }
}
