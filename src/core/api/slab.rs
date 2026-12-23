//! core/api/slab.rs (v1.0)
//!
//! The Slab integration (docs/0108 E2.7 — the E2.7 "Slab adoption" trigger).
//! Slab (github.com/coding-jackalope/Slab, MIT by the Love2D Community,
//! vendored unmodified under `runtime/slab/`) is a pure-Lua immediate-mode
//! GUI that talks exclusively to LOVE's calls. Two pieces wire it up:
//!
//! 1. The vendored module tree registers as `package.preload` entries
//!    (`slab.Slab`, `slab.API`, `slab.Internal.UI.Button`, ...), so a game
//!    just does `require("slab")`. Preload entries ride searcher 1, which
//!    install_require keeps at the front — and live reload never clears
//!    them (engine-shipped libraries behave like `evolved`: re-require
//!    after a data reload is a plain table reuse, no re-exec, no state
//!    loss).
//! 2. `runtime/slab_bridge.lua` (embedded, like util/timer) installs as the
//!    `love` global: the backend Slab expects, mapped onto gfx/input — the
//!    palette-quantized renderer, the transform stack, the scissor
//!    emulation, and the `love.pump(dt, slab)` event feeder.
//!
//! The bridge is draw-free at boot, so this registration is headless-safe
//! (the contract test boots Slab + builds windows with no GL context).
//! The GPU draw path is the editor's, in `_draw`, behind the same
//! draw-context guard every gfx call rides.

use crate::core::SLAB_MODULES;
use mlua::prelude::*;

pub fn register_slab(lua: &Lua) -> LuaResult<()> {
    // package.preload[name] = the chunk function itself: require calls it
    // with the module name, the chunk ignores it and returns its table.
    // The `@name` chunk shape makes debug.getinfo's source carry a path,
    // which Slab's SLAB_FILE_PATH matches ("/slab/API.lua" -> "slab/").
    let package: LuaTable = lua.globals().get("package")?;
    let preload: Option<LuaTable> = package.get("preload")?;
    let preload = match preload {
        Some(t) => t,
        None => {
            let t = lua.create_table()?;
            package.set("preload", &t)?;
            t
        }
    };
    for (name, bytes, is_bin) in SLAB_MODULES.iter() {
        if *is_bin || name.starts_with('/') {
            // Assets (the "/Internal/Resources/..." entries) ride the
            // bridge — textures through its SlabTextures map, styles
            // through its embedded love.filesystem copy. Only the dotted
            // Lua tree is require-able.
            continue;
        }
        let src = std::str::from_utf8(bytes)
            .map_err(|e| mlua::Error::external(format!("slab module {name}: {e}")))?;
        let path = name.replace('.', "/");
        let make_chunk = || {
            lua.load(src)
                .set_name(format!("@{path}.lua"))
                .into_function()
        };
        preload.set(*name, make_chunk()?)?;
        // Slab's internals require through a GLOBAL SLAB_PATH (set by
        // Slab.lua from its first vararg) concatenated with a leading-dot
        // subpath: "slab." .. ".Internal.UI.Button" = "slab..Internal.UI.
        // Button". Upstream relies on filesystem path collapse ("slab//
        // API.lua" opens fine on disk); preload has no such collapse, so
        // every module also registers under the doubled spelling the
        // runtime chain actually produces.
        let doubled = format!("slab..{}", name.trim_start_matches("slab."));
        preload.set(doubled, make_chunk()?)?;
    }
    // The bare `slab` entry (what games require) routes through the dotted
    // `slab.Slab` chunk: Slab.lua derives its module prefix from its first
    // vararg ("slab.Slab" -> "slab."), so requiring it as bare "slab" would
    // leave SLAB_PATH empty and break every internal require.
    let wrapper = lua
        .load("return require('slab.Slab')")
        .set_name("@slab/init.lua")
        .into_function()?;
    preload.set("slab", wrapper)?;

    // The love backend. Nothing here draws at boot; the `love` global is
    // inert until a host requires Slab and drives it.
    let love: LuaTable = lua
        .load(include_str!("../../../runtime/slab_bridge.lua"))
        .set_name("usagi/slab_bridge.lua")
        .eval()?;
    lua.globals().set("love", love)?;
    Ok(())
}

#[cfg(test)]
mod tests;
