//! core/lua/error.rs (v1.0)
//!
//! Per-frame error recording for the on-screen overlay. Logs to stderr only
//! when the message changes, so a per-frame Lua error doesn't spam the terminal.

use mlua::prelude::*;

pub fn record_err(state: &mut Option<String>, label: &str, result: LuaResult<()>) {
    if let Err(e) = result {
        let msg = format!("{}: {}", label, e);
        if state.as_deref() != Some(msg.as_str()) {
            crate::msg::err!("{}", msg);
            *state = Some(msg);
        }
    }
}
