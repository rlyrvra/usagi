//! session/reset.rs (v1.1)
//!
//! Hard reset (F5 / Ctrl+R / Cmd+R, pause-menu Reset Game) and Lua-registered
//! menu-item callbacks.
//!
//! Reset rebuilds the whole Lua VM, so no script state survives — globals and
//! `package.loaded` alike, including mutated require tables that a bare
//! `_init` re-run would leave behind. Effects clear *before* `_init` so fresh
//! init-time effect calls stick and a long prior hitstop can't freeze the new
//! run. Menu-item callbacks drain against the old VM before it drops, and
//! session-side caches bound to the old VM are refreshed at the swap:
//! `_update` / `_draw` / the `usagi` table are re-read, and the heap guard's
//! compiled `collectgarbage('isrunning')` probe is cleared
//! (`HeapGuard::on_vm_reset`) — a stale probe would panic on its next call,
//! since mlua function values hold weak references to their VM.
//!
//! `fire_menu_item` releases the store borrow before calling into Lua: the
//! callback may itself register or clear items.

use super::Session;
use crate::core::assets::load_script;
use crate::core::lua::{new_lua, record_err};
use mlua::prelude::*;

impl Session {
    pub(super) fn reset_game(&mut self) {
        self.pause.close();
        self.effects.borrow_mut().reset();
        // Fresh run: the fixed-step accumulator never crosses a reset.
        self.stepper.reset();
        self.draw_alpha = None;
        // Fresh run: the camera returns to the identity view (offset + stack).
        // A hard reset must not inherit the previous run's scroll position.
        crate::core::draw_context::camera_reset();
        // Fresh run: the per-sprite shader scope clears too (loaded shaders
        // stay - they are assets, like the sprite sheet).
        self.sprite_shaders.borrow_mut().reset();
        // Fresh run: named palettes vanish and the boot palette returns (the
        // hook re-bakes the art textures back to base colors, so the sheet
        // never carries the previous run's theme into the new _init).
        crate::core::palette::clear_registry();
        crate::features::menu_items::drain_into_lua(&self.menu_items, &self.lua);
        let lua = new_lua();
        if let Err(e) = self.install_apis(&lua) {
            let msg = format!("reset: {e}");
            crate::msg::err!("{msg}");
            self.last_error = Some(msg);
            return;
        }
        self.last_error = None;
        let loaded = load_script(&lua, self.vfs.as_ref());
        record_err(&mut self.last_error, "reset load", loaded);
        self.lua = lua;
        // The heap guard cached its `is_running` probe against the VM we
        // just dropped; a stale call would panic ("Lua instance is
        // destroyed"). Clear it so the next tick recompiles against the
        // new VM.
        self.gc_guard.on_vm_reset();
        match self.lua.globals().get::<LuaTable>("usagi") {
            Ok(t) => self.usagi_tbl = t,
            Err(e) => {
                let msg = format!("reset: {e}");
                crate::msg::err!("{msg}");
                self.last_error = Some(msg);
                return;
            }
        }
        self.update = self.lua.globals().get("_update").ok();
        self.draw = self.lua.globals().get("_draw").ok();
        self.tick_run = super::lifecycle::subsystem_tick_run(&self.lua);
        if let Ok(init) = self.lua.globals().get::<LuaFunction>("_init") {
            record_err(&mut self.last_error, "_init", init.call::<()>(()));
        }
        if self.last_error.is_none() {
            crate::msg::info!("reset");
        }
    }

    /// Invokes a registered callback by index, then closes the menu unless the
    /// callback returned Lua `true`. Lookup failures and callback errors log
    /// like `_update` / `_draw` errors; a broken callback can't crash the engine.
    pub(super) fn fire_menu_item(&mut self, idx: usize) {
        let key = {
            let items = self.menu_items.borrow();
            let Some(item) = items.get(idx) else {
                crate::msg::warn!("menu_item: index {idx} out of range, ignoring");
                return;
            };
            match self.lua.registry_value::<LuaFunction>(&item.callback) {
                Ok(f) => f,
                Err(e) => {
                    crate::msg::err!("menu_item callback lookup: {e}");
                    return;
                }
            }
        };
        let stay_open = match key.call::<LuaValue>(()) {
            Ok(LuaValue::Boolean(true)) => true,
            Ok(_) => false,
            Err(e) => {
                let msg = format!("menu_item callback: {e}");
                crate::msg::err!("{msg}");
                self.last_error = Some(msg);
                false
            }
        };
        if !stay_open {
            self.pause.close();
        }
    }
}
