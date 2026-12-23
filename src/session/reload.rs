//! session/reload.rs (v2.1)
//!
//! Dev-mode asset reload, driven by `reload_watcher` events rather than mtime
//! polling. One drain per frame; flags gate which libraries reload. A `.lua`
//! or `data/` event re-execs the entry chunk without `_init` (F5 is the
//! full-VM reset). Asset libraries keep their internal `reload_if_changed`
//! check as a safety net — notify is the gate, the library's manifest diff
//! decides whether bytes actually changed.
//!
//! Script reloads compile before they run (v2.1): every `.lua` path the
//! watcher reported since the last successful reload is compiled — not
//! executed — through the same VFS and preprocessor a real load uses. If any
//! of them fails, the reload is skipped entirely: no module is cleared, no
//! global changes, the previous callbacks keep running, and the error shows
//! the same way reload errors do (log + `last_error` overlay). The pending
//! set survives the skip, so a file fixed later re-checks together with
//! everything else saved since the last good reload. An untouched broken
//! file nothing requires never enters the set, so it can't block a reload.
//!
//! Module identity survives the reload itself (see core/assets/script.rs):
//! `clear_user_modules` stashes each dropped table and require merges the
//! re-run chunk into the old table, so objects created before the save pick
//! up edited methods.
//!
//! A failed script reload keeps the previous callbacks running so a
//! half-saved file can't kill the session.
//!
//! Web/Android: no filesystem watcher (bundle backends are immutable and
//! `Session::reload` is false there), so the frame loop gates the drain call
//! off entirely on those targets.

use super::Session;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use super::helpers::load_palette_from_vfs;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use crate::core::assets::{clear_user_modules, compile_scripts, load_script};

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
            // Accumulate the changed paths first: a syntax error keeps them
            // pending, so edits saved while the project was broken all apply
            // on the next good save (including to other files).
            for path in &flags.lua_paths {
                self.pending_lua.insert(path.to_string_lossy().into_owned());
            }
            let pending: Vec<String> = self.pending_lua.iter().cloned().collect();
            // Compile before touching anything. Only a compile failure
            // skips the reload; runtime failures apply like they always did.
            if let Err(detail) = compile_scripts(&self.lua, self.vfs.as_ref(), &pending) {
                let msg = format!("reload skipped (compile): {detail}");
                crate::msg::err!("{msg}");
                self.last_error = Some(msg);
                return;
            }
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
            // The files ran (or the runtime error already surfaced); either
            // way a fresh save re-checks from scratch. Only the compile skip
            // above keeps the set.
            self.pending_lua.clear();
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
                let pico8 = crate::core::palette::Palette::pico8();
                crate::core::palette::set_base(pico8.clone());
                crate::core::palette::set_active(pico8);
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
}
