//! core/api/usagi_console.rs (v1.0)
//!
//! The dev-console Lua surface (docs/0003 P2.4) plus the `print` routing:
//!
//! - `usagi.console_cmd(name, state_key)` stores STRING keys (not closures),
//!   so a live reload re-binds commands for free: `/heal 99` resolves
//!   `State["heal"]` at invocation time and calls it with the argument
//!   string. Same name replaces in place.
//! - `print` is wrapped ONCE at registration (dev builds only - the caller
//!   gates on `dev`): every printed line still reaches stdout through the
//!   original print AND lands in the console buffer, so opening the console
//!   shows the session's scrollback.
//!
//! Both closures share the session's `Rc<RefCell<Console>>` with the frame
//! loop. Registered from `install_game_apis` so boot and F5 install the
//! identical surface.

use crate::features::console::Console;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register_console_api(lua: &Lua, console: &Rc<RefCell<Console>>, dev: bool) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;

    // usagi.console_cmd(name, state_key)
    let cmds = Rc::clone(console);
    let console_cmd = lua.create_function(move |_, (name, state_key): (String, String)| {
        if name.is_empty()
            || name.contains(' ')
            || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            return Err(mlua::Error::external(
                "usagi.console_cmd: name must be non-empty, space-free, and start with a letter",
            ));
        }
        if state_key.is_empty() {
            return Err(mlua::Error::external(
                "usagi.console_cmd: state_key must be a non-empty State key",
            ));
        }
        cmds.borrow_mut().register_command(&name, &state_key);
        Ok(())
    })?;
    usagi.set(
        "console_cmd",
        wrap(lua, console_cmd, "usagi.console_cmd", &["string", "string"])?,
    )?;

    // print routing (dev only): wrap the existing global print. The original
    // is captured at registration (before any game code can rebind it).
    if dev {
        let original: LuaFunction = lua.globals().get("print")?;
        let sink = Rc::clone(console);
        let shim = lua.create_function(move |lua, args: LuaMultiValue| {
            let mut parts: Vec<String> = Vec::with_capacity(args.len());
            for v in args.iter() {
                let tostring: LuaFunction = lua.globals().get("tostring")?;
                let s: String = tostring.call(v.clone())?;
                parts.push(s);
            }
            sink.borrow_mut().push_line(&parts.join("\t"));
            // Stdout keeps flowing (the log is the source of truth).
            let _ = original.call::<()>(LuaMultiValue::from_iter(args.into_iter()));
            Ok(())
        })?;
        lua.globals().set("print", shim)?;
    }
    Ok(())
}

use crate::core::api::wrap;
