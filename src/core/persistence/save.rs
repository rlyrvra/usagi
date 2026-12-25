//! core/persistence/save.rs (v4.1)
//!
//! Persistent save data: one Lua table round-tripped through JSON.
//! `usagi.save(t)` / `usagi.load()` (nil on first run). JSON keeps saves
//! human-editable and avoids the code-execution surface of Lua-source saves.
//!
//! Storage: native `<data_dir>/<game_id>/save.json`. Desktop resolves the
//! data dir through `directories`; Android keys off the NativeActivity
//! internal data path captured by the runtime bridge
//! (`core/platform/android.rs`); web uses localStorage under
//! `usagi.save.<game_id>` through the shared JS shim. `game_id` is
//! validated at the first save/load call, not at startup, so games that
//! never persist don't need one.
//!
//! Slots (v4.1): every function takes an optional slot. Slotless calls keep
//! today's byte-identical paths/keys (`save.json`,
//! `usagi.save.<game_id>`); a slot writes `save-<slot>.json` /
//! `usagi.save.<game_id>.<slot>`. Slot names validate against
//! `[a-z0-9_-]{1,32}` (a bad slot is a catchable error naming the rule) so
//! one filesystem scanner can list them; `list_slots` sorts names.
//!
//! Invariants:
//! - The shape validator rejects sparse integer keys and mixed string/int
//!   keys up front, so mlua's border behavior can't silently truncate data.
//!   Shared by `usagi.save` and `usagi.to_json`.
//! - Native writes are atomic: `save.json.tmp` then rename. A crash mid-write
//!   leaves the previous save intact and a stale `.tmp` we ignore on read.
//! - Clearing a missing save is a no-op, not an error, on both backends.
//! - The web kv primitives are `pub(crate)` so settings/keymap/pad_map share
//!   one localStorage backend.

use crate::game_id::GameId;
use mlua::{Lua, LuaSerdeExt, Value};
#[cfg(not(target_os = "emscripten"))]
use std::path::PathBuf;

/// Pretty-prints a Lua value as JSON. Tables are shape-validated up front so
/// the dev gets a clear "JSON can't hold this" message instead of silent data
/// loss at mlua's array border. Shared by `usagi.save` and `usagi.to_json`.
pub fn lua_to_json(lua: &Lua, value: Value) -> mlua::Result<String> {
    if let Value::Table(ref t) = value {
        validate_json_table(t)?;
    }
    let json: serde_json::Value = lua.from_value(value)?;
    serde_json::to_string_pretty(&json)
        .map_err(|e| mlua::Error::external(format!("JSON: serialize: {e}")))
}

/// Rejects shapes that don't round-trip through JSON: integer keys that
/// aren't a dense `1..n` array, mixed string+integer keys, and other key
/// types. Error text names the workaround (`tostring(k)` for maps, fill
/// `1..n` for arrays). `JSON:` prefix because `usagi.to_json` shares this.
fn validate_json_table(table: &mlua::Table) -> mlua::Result<()> {
    // Key width follows the backend's `lua_Integer`: always 64-bit on Lua
    // 5.5, but `ptrdiff_t` on LuaJIT — 32-bit on 32-bit targets (the armv7
    // Android build). Collecting into `mlua::Integer` (instead of a hard
    // i64) keeps this function width-agnostic so the luajit flavor
    // compiles everywhere; every value a LuaJIT build can report as an
    // integer key fits its own `lua_Integer` by definition.
    let mut int_keys: Vec<mlua::Integer> = Vec::new();
    let mut string_count: usize = 0;
    let mut nested: Vec<mlua::Table> = Vec::new();
    for pair in table.pairs::<Value, Value>() {
        let (k, v) = pair?;
        match k {
            Value::String(_) => string_count += 1,
            Value::Integer(n) => int_keys.push(n),
            Value::Number(n)
                if n.is_finite() && n.fract() == 0.0 && n.abs() < (mlua::Integer::MAX as f64) =>
            {
                int_keys.push(n as mlua::Integer);
            }
            other => {
                return Err(mlua::Error::external(format!(
                    "JSON: table key must be a string or 1..n integer; got {}. \
                     JSON only supports string keys (and 1..n arrays).",
                    other.type_name()
                )));
            }
        }
        if let Value::Table(t) = v {
            nested.push(t);
        }
    }
    if string_count > 0 && !int_keys.is_empty() {
        return Err(mlua::Error::external(
            "JSON: table mixes string and integer keys. JSON tables hold either a \
             map (all string keys) or a dense 1..n array, not both. \
             Convert integer keys with tostring(k) to save as a map.",
        ));
    }
    if !int_keys.is_empty() {
        int_keys.sort_unstable();
        let count = int_keys.len() as mlua::Integer;
        let dense_1_to_n = int_keys.first() == Some(&1) && int_keys.last() == Some(&count);
        if !dense_1_to_n {
            return Err(mlua::Error::external(format!(
                "JSON: integer-keyed table must be a dense 1..n array (no gaps, starting at 1); \
                 got keys {int_keys:?}. \
                 Convert the keys with tostring(k) to save as a map, or fill 1..n for an array.",
            )));
        }
    }
    for t in nested {
        validate_json_table(&t)?;
    }
    Ok(())
}

/// JSON arrays become 1-indexed Lua arrays; objects become string-keyed
/// tables. Malformed input is a Lua error, not a panic.
pub fn json_to_lua(lua: &Lua, s: &str) -> mlua::Result<Value> {
    let json: serde_json::Value =
        serde_json::from_str(s).map_err(|e| mlua::Error::external(format!("load: parse: {e}")))?;
    lua.to_value(&json)
}

/// Catches the obvious filesystem footguns (empty, traversal, separators).
/// Not a security boundary.
pub fn validate_game_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("game_id cannot be empty".into());
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err(format!(
            "game_id '{id}' contains illegal characters (no '/', '\\', or '..')"
        ));
    }
    Ok(())
}

/// Slot names validate against `[a-z0-9_-]{1,32}`: one rule the filesystem
/// scan (`save-<slot>.json`), the localStorage keys
/// (`usagi.save.<game_id>.<slot>`), and the SaveInspector picker can all
/// rely on. Empty is legal (callers treat `None`/empty as the slotless
/// base save).
pub fn validate_slot(slot: &str) -> Result<(), String> {
    if slot.is_empty() {
        return Ok(());
    }
    let ok_len = slot.len() <= 32;
    let ok_chars = slot
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if ok_len && ok_chars {
        return Ok(());
    }
    Err(format!(
        "slot '{slot}' must match [a-z0-9_-]{{1,32}} (lowercase letters, digits, '_', '-')"
    ))
}

/// Slot suffix for file names: empty = the slotless base save. Native
/// builds only - the web keys use `slot_key_suffix` (dots, not dashes).
#[cfg(not(target_os = "emscripten"))]
fn slot_suffix(slot: Option<&str>) -> String {
    match slot {
        None | Some("") => String::new(),
        Some(s) => format!("-{s}"),
    }
}

/// Web key suffix: `.<slot>` (dots, not dashes, under the `usagi.save.` ns).
#[cfg(target_os = "emscripten")]
fn slot_key_suffix(slot: Option<&str>) -> String {
    match slot {
        None | Some("") => String::new(),
        Some(s) => format!(".{s}"),
    }
}

#[cfg(not(target_os = "emscripten"))]
pub fn save_dir(game_id: &GameId) -> std::io::Result<PathBuf> {
    // Android: `directories` has no Android backend, and app processes have
    // no $HOME or XDG vars, so it would return None for every call and every
    // `usagi.save`/`usagi.load` would hard-error at `_init` ("could not
    // resolve data dir for this OS"). The runtime bridge instead captures the
    // NativeActivity internal data path (`/data/user/0/<pkg>/files`) into a
    // process-wide slot before the session starts — see
    // `core/platform/android.rs::install_data_path`, which `run_android`
    // calls before any persistence call can run. A `None` here therefore
    // means a boot-wiring bug, and the message says exactly that rather
    // than a generic resolver failure.
    #[cfg(target_os = "android")]
    {
        crate::core::platform::android::data_path()
            .map(|root| root.join(game_id.as_str()))
            .ok_or_else(|| {
                std::io::Error::other(
                    "android data dir unavailable (install_data_path must run before persistence)",
                )
            })
    }
    // Desktop: the `directories` crate resolves the per-OS data dir. Empty
    // qualifier/organization keep the macOS path short:
    // `~/Library/Application Support/<game_id>` rather than `.../<org>.<game_id>`.
    #[cfg(not(target_os = "android"))]
    {
        use directories::ProjectDirs;
        ProjectDirs::from("", "", game_id.as_str())
            .map(|p| p.data_dir().to_path_buf())
            .ok_or_else(|| std::io::Error::other("could not resolve data dir for this OS"))
    }
}

/// Returns the path even when the file doesn't exist yet, so callers can
/// display "would be saved at: ..." messaging. `slot` = `None`/empty keeps
/// the historical `save.json`; a slot writes `save-<slot>.json` next to it.
#[cfg(not(target_os = "emscripten"))]
pub fn save_path(game_id: &GameId, slot: Option<&str>) -> std::io::Result<PathBuf> {
    Ok(save_dir(game_id)?.join(format!("save{}.json", slot_suffix(slot))))
}

/// No-op when the file is missing. The parent dir stays; it's reused on the
/// next write.
#[cfg(not(target_os = "emscripten"))]
pub fn clear_save(game_id: &GameId, slot: Option<&str>) -> std::io::Result<()> {
    let path = save_path(game_id, slot)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_os = "emscripten"))]
pub fn write_save(game_id: &GameId, slot: Option<&str>, contents: &str) -> std::io::Result<()> {
    let dir = save_dir(game_id)?;
    std::fs::create_dir_all(&dir)?;
    let final_path = dir.join(format!("save{}.json", slot_suffix(slot)));
    let tmp_path = dir.join(format!("save{}.json.tmp", slot_suffix(slot)));
    std::fs::write(&tmp_path, contents)?;
    std::fs::rename(&tmp_path, &final_path)?;
    Ok(())
}

#[cfg(not(target_os = "emscripten"))]
pub fn read_save(game_id: &GameId, slot: Option<&str>) -> std::io::Result<Option<String>> {
    let path = save_path(game_id, slot)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Sorted slot names from the save dir: every `save-<slot>.json` (never the
/// slotless `save.json`, never `.tmp` files). Desktop-only scan; the web
/// backend enumerates its localStorage prefix instead.
#[cfg(not(target_os = "emscripten"))]
pub fn list_slots(game_id: &GameId) -> std::io::Result<Vec<String>> {
    let dir = save_dir(game_id)?;
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(slot) = name
            .strip_prefix("save-")
            .and_then(|s| s.strip_suffix(".json"))
        else {
            continue;
        };
        // validate_slot guarantees the charset, so the scanner can't pick up
        // a file a bad caller planted with traversal characters.
        if validate_slot(slot).is_ok() {
            out.push(slot.to_string());
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(target_os = "emscripten")]
mod web {
    use super::{slot_key_suffix, validate_slot};
    use std::ffi::{CStr, CString};
    use std::os::raw::c_char;
    // Defined by `web/usagi_save.js` and linked via `--js-library`.
    // `usagi_save_read` returns a malloc'd C string the caller must
    // free with `usagi_save_free`, or a null pointer if the key is
    // absent. We could free with `libc::free` directly but routing it
    // through the JS side keeps the allocation lifecycle symmetric.
    unsafe extern "C" {
        fn usagi_save_write(key: *const c_char, val: *const c_char);
        fn usagi_save_read(key: *const c_char) -> *mut c_char;
        fn usagi_save_remove(key: *const c_char);
        fn usagi_save_free(val: *mut c_char);
    }
    /// Generic kv write into the JS storage shim (a plain localStorage
    /// proxy). `pub(crate)` so settings/keymap/pad_map share one backend.
    pub(crate) fn kv_write(key: &str, val: &str) -> std::io::Result<()> {
        let key = CString::new(key).map_err(|_| std::io::Error::other("key contained NUL byte"))?;
        let val =
            CString::new(val).map_err(|_| std::io::Error::other("value contained NUL byte"))?;
        unsafe {
            usagi_save_write(key.as_ptr(), val.as_ptr());
        }
        Ok(())
    }
    /// Generic kv read; see `kv_write`.
    pub(crate) fn kv_read(key: &str) -> std::io::Result<Option<String>> {
        let key = CString::new(key).map_err(|_| std::io::Error::other("key contained NUL byte"))?;
        unsafe {
            let p = usagi_save_read(key.as_ptr());
            if p.is_null() {
                return Ok(None);
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            usagi_save_free(p);
            Ok(Some(s))
        }
    }
    /// Generic kv delete.
    pub(crate) fn kv_remove(key: &str) -> std::io::Result<()> {
        let key = CString::new(key).map_err(|_| std::io::Error::other("key contained NUL byte"))?;
        unsafe {
            usagi_save_remove(key.as_ptr());
        }
        Ok(())
    }
    // Enumerates localStorage keys under `prefix` via the JS shim: returns
    // a malloc'd JSON array of suffixes the caller frees with
    // `usagi_save_free`.
    unsafe extern "C" {
        fn usagi_save_list(prefix: *const c_char) -> *mut c_char;
    }
    pub(crate) fn kv_list(prefix: &str) -> std::io::Result<Vec<String>> {
        let prefix =
            CString::new(prefix).map_err(|_| std::io::Error::other("key contained NUL byte"))?;
        let p = unsafe { usagi_save_list(prefix.as_ptr()) };
        if p.is_null() {
            return Ok(Vec::new());
        }
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { usagi_save_free(p) };
        serde_json::from_str(&s)
            .map_err(|e| std::io::Error::other(format!("save list decode: {e}")))
    }
    pub fn write_save(
        game_id: &super::GameId,
        slot: Option<&str>,
        contents: &str,
    ) -> std::io::Result<()> {
        kv_write(
            &format!("usagi.save.{}{}", game_id.as_str(), slot_key_suffix(slot)),
            contents,
        )
    }
    pub fn read_save(
        game_id: &super::GameId,
        slot: Option<&str>,
    ) -> std::io::Result<Option<String>> {
        kv_read(&format!(
            "usagi.save.{}{}",
            game_id.as_str(),
            slot_key_suffix(slot)
        ))
    }
    /// `removeItem` on a missing key is silent, mirroring native
    /// `clear_save`'s "clearing an empty save isn't an error".
    pub fn clear_save(game_id: &super::GameId, slot: Option<&str>) -> std::io::Result<()> {
        kv_remove(&format!(
            "usagi.save.{}{}",
            game_id.as_str(),
            slot_key_suffix(slot)
        ))
    }
    /// Web scan: every localStorage key under `usagi.save.<game_id>.` (the
    /// dot keeps the slotless base key out of the list).
    pub fn list_slots(game_id: &super::GameId) -> std::io::Result<Vec<String>> {
        let mut out = kv_list(&format!("usagi.save.{}.", game_id.as_str()))?;
        out.retain(|s| validate_slot(s).is_ok());
        out.sort();
        Ok(out)
    }
}
#[cfg(target_os = "emscripten")]
pub use web::{clear_save, list_slots, read_save, write_save};
// Shared kv primitives: settings/keymap/pad_map land on web localStorage
// with the same semantics as save data.
#[cfg(target_os = "emscripten")]
pub(crate) use web::{kv_read, kv_write};

#[cfg(test)]
mod tests;
