//! features/menu_items.rs (v2.1)
//!
//! Lua-registered pause-menu rows (`usagi.menu_item`), capped at
//! `MENU_ITEM_LIMIT`. Labels render between Continue and Settings on the Top
//! view; the pause module only reads the label snapshot.
//!
//! Invariants:
//! - Over-cap registration is a Lua error, never a silent drop. Replacing an
//!   existing label never grows the store, so it is exempt from the cap.
//! - Registering a label that already exists REPLACES that entry's callback
//!   and keeps its position: top-level `usagi.menu_item` calls re-run on
//!   every live-reload save, and without replace-by-label they would pile
//!   duplicates into the menu until the cap errors out.
//! - Callbacks live in Lua's registry, so the store must be drained against the
//!   *old* VM before `reset_game` drops it.
//! - `register_api` runs from `install_core_apis`, so `usagi.menu_item`
//!   exists before the entry chunk runs (top-level registration works on
//!   first boot) and the bindings survive F5 like every other core API.
//! - The borrow is released before any Lua call: a callback may itself register
//!   or clear items.

use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Maximum number of items a game can register at once. Picked low
/// to keep the Top list scannable and to discourage piling secondary
/// game menus into the pause overlay. Going past the cap is a
/// programmer error, not a silent drop.
pub const MENU_ITEM_LIMIT: usize = 3;

/// One registered entry: the label to draw and the Lua callback to
/// invoke when the player selects it. The callback is stashed in
/// Lua's registry so it survives across the function-call boundary.
pub struct MenuItem {
    pub label: String,
    pub callback: LuaRegistryKey,
}

pub type MenuItemStore = Rc<RefCell<Vec<MenuItem>>>;

pub fn new_store() -> MenuItemStore {
    Rc::new(RefCell::new(Vec::with_capacity(MENU_ITEM_LIMIT)))
}

/// Snapshot the labels for the pause menu's draw / nav code. Cloned
/// once per frame so the menu doesn't have to hold a `RefCell` borrow
/// across its draw call.
pub fn snapshot_labels(store: &MenuItemStore) -> Vec<String> {
    store.borrow().iter().map(|i| i.label.clone()).collect()
}

/// Drains every registered item, removing each callback from Lua's
/// registry. Used by `reset_game` before re-running `_init` so the
/// fresh `_init` starts from an empty slate.
pub fn drain_into_lua(store: &MenuItemStore, lua: &Lua) {
    for item in store.borrow_mut().drain(..) {
        // Registry removal failures only happen for invalid keys; the
        // values came from this same Lua, so this should never fail.
        // Ignore the result so a transient quirk can't poison reset.
        let _ = lua.remove_registry_value(item.callback);
    }
}

/// Installs `usagi.menu_item` and `usagi.clear_menu_items` against the
/// shared store. Both attach to the existing `usagi` Lua table set up
/// by `api::setup_api`.
pub fn register_api(lua: &Lua, store: &MenuItemStore) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;
    let s = Rc::clone(store);
    let menu_item = lua.create_function(move |lua, (label, cb): (LuaString, LuaFunction)| {
        let label = label.to_string_lossy();
        let mut items = s.borrow_mut();
        // Same label => replace the callback in place, keep the position.
        // The old registry key is dropped so the previous callback doesn't
        // linger in the registry. Replacement never grows the store, so the
        // cap only gates NEW labels.
        if let Some(idx) = items.iter().position(|i| i.label == label) {
            let callback = lua.create_registry_value(cb)?;
            let old = std::mem::replace(&mut items[idx].callback, callback);
            items[idx].label = label.clone();
            let _ = lua.remove_registry_value(old);
            return Ok(());
        }
        if items.len() >= MENU_ITEM_LIMIT {
            return Err(LuaError::RuntimeError(format!(
                "usagi.menu_item: cap of {MENU_ITEM_LIMIT} items reached; \
                 call usagi.clear_menu_items() to reset"
            )));
        }
        let callback = lua.create_registry_value(cb)?;
        items.push(MenuItem { label, callback });
        Ok(())
    })?;
    usagi.set(
        "menu_item",
        crate::api::wrap(lua, menu_item, "usagi.menu_item", &["string", "function"])?,
    )?;
    let s = Rc::clone(store);
    let clear = lua.create_function(move |lua, ()| {
        drain_into_lua(&s, lua);
        Ok(())
    })?;
    usagi.set(
        "clear_menu_items",
        crate::api::wrap(lua, clear, "usagi.clear_menu_items", &[])?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::api::setup_api;

    /// Boots a bare VM with the engine API + the menu-item store registered,
    /// the way a session does, and returns the Lua handle.
    fn booted_lua() -> (Lua, MenuItemStore) {
        let lua = Lua::new();
        setup_api(&lua, false).unwrap();
        let store = new_store();
        register_api(&lua, &store).unwrap();
        (lua, store)
    }

    /// Registering the same label again must replace the callback and keep
    /// the position instead of appending a duplicate — the live-reload
    /// contract: top-level `usagi.menu_item` calls re-run on every save.
    #[test]
    fn menu_item_same_label_replaces_in_place() {
        let (lua, store) = booted_lua();
        lua.load(
            r#"
usagi.menu_item("poke", function() first = (first or 0) + 1; return true end)
usagi.menu_item("mid", function() return true end)
usagi.menu_item("poke", function() second = (second or 0) + 1; return true end)
"#,
        )
        .exec()
        .unwrap();
        let items = store.borrow();
        assert_eq!(
            items.len(),
            2,
            "same-label re-registration must not grow the store"
        );
        assert_eq!(
            items[0].label, "poke",
            "the replaced entry keeps its position"
        );
        assert_eq!(items[1].label, "mid");
        drop(items);
        // Which callback is stored for index 0: the replacement must run,
        // the first registration must not.
        let f: LuaFunction = {
            let items = store.borrow();
            lua.registry_value(&items[0].callback).unwrap()
        };
        f.call::<()>(()).unwrap();
        let first: Option<i32> = lua.globals().get("first").unwrap();
        let second: Option<i32> = lua.globals().get("second").unwrap();
        assert_eq!(first, None, "the replaced-out callback must not run");
        assert_eq!(second, Some(1), "the replacement callback ran");
    }

    /// The cap only counts NEW labels: replacements never grow the store, so
    /// re-registering the same three labels forever stays at three.
    #[test]
    fn menu_item_replacement_is_exempt_from_cap() {
        let (lua, store) = booted_lua();
        lua.load(
            r#"
usagi.menu_item("a", function() return true end)
usagi.menu_item("b", function() return true end)
usagi.menu_item("c", function() return true end)
"#,
        )
        .exec()
        .unwrap();
        for _ in 0..5 {
            lua.load(
                r#"
usagi.menu_item("a", function() return true end)
usagi.menu_item("b", function() return true end)
usagi.menu_item("c", function() return true end)
"#,
            )
            .exec()
            .unwrap();
        }
        assert_eq!(store.borrow().len(), 3);
        // A genuinely new label at the cap still errors.
        let err = lua
            .load(r#"usagi.menu_item("d", function() return true end)"#)
            .exec()
            .unwrap_err();
        assert!(
            err.to_string().contains("cap of 3"),
            "new label over cap must still error, got: {err}"
        );
    }
}
