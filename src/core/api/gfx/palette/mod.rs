//! core/api/gfx/palette.rs (v1.0)
//!
//! Whole-palette theme swaps (docs/0003 P2.13). The palette itself has always
//! been the engine's color spine — `palette.png` at boot, slot lookups at
//! draw time, the recolor cache for `*_swapped` draws. What was missing was
//! the runtime surface: define named palettes, swap the active palette 1:1 by
//! slot index (the theme use case — day/night/season palettes), read back the
//! state for editor UI.
//!
//! Semantics:
//! - `palette_define(name, colors)` registers (or replaces) a named palette.
//!   Colors are `0xRRGGBB` integers or `"#rgb"`/`"#rrggbb"` strings, a dense
//!   1..n array; slot 1 gets colors[1], slot 2 colors[2], and so on.
//! - `palette_use(name)` installs the named palette atomically: every
//!   palette-resolved color (shapes, text tints, particles) shows the new
//!   RGBs immediately, and the re-bake hook rewrites the sheet + named-image
//!   textures 1:1 by slot so art follows the theme too. Refused inside
//!   `_draw` (the frame is reading those textures).
//! - `palette_reset()` returns to the boot palette (Pico-8 or `palette.png`).
//! - `palette_active()` / `palette_names()` / `palette_colors(name?)` read
//!   the state back (the editor's picker rows).
//!
//! The closures are GfxCtx-free on purpose (the `register_clip` pattern) so
//! headless tests bind them against a bare table; the texture re-bake rides
//! the hook the session installs (`core/recolor::install_theme_hook`), and
//! headless switches are state-only.

use super::GfxCtx;
use crate::core::lua::wrap;
use crate::core::palette::{self, Palette};
use mlua::prelude::*;
use sola_raylib::prelude::Color;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    // The session-side hook: every palette switch re-bakes the sheet and the
    // named images old -> new, then drops the recolor cache. Installed here
    // (once per registration; the thread-local survives F5) instead of at
    // boot so a headless session never grows one.
    crate::core::recolor::install_theme_hook(
        ctx.sprites.clone(),
        ctx.images.clone(),
        ctx.recolor.clone(),
    );
    register_palette(lua, gfx_tbl)
}

/// GfxCtx-free registration: the whole surface is palette-registry state, no
/// asset handles. Headless tests bind exactly this.
pub(crate) fn register_palette(lua: &Lua, gfx_tbl: &LuaTable) -> LuaResult<()> {
    let define = lua.create_function(move |_, (name, colors): (String, LuaTable)| {
        if name.trim().is_empty() {
            return Err(mlua::Error::external(
                "gfx.palette_define: palette name must be a non-empty string",
            ));
        }
        let parsed = parse_colors(&colors).map_err(mlua::Error::external)?;
        palette::define_theme(&name, Palette::from_colors(parsed));
        Ok(())
    })?;
    gfx_tbl.set(
        "palette_define",
        wrap(lua, define, "gfx.palette_define", &["string", "table"])?,
    )?;

    let use_palette = lua.create_function(move |_, name: String| {
        if crate::core::draw_context::is_drawing() {
            return Err(mlua::Error::external(
                "gfx.palette_use re-bakes textures - call it from _init or _update, not _draw",
            ));
        }
        palette::use_theme(&name).map_err(mlua::Error::external)
    })?;
    gfx_tbl.set(
        "palette_use",
        wrap(lua, use_palette, "gfx.palette_use", &["string"])?,
    )?;

    let reset = lua.create_function(move |_, ()| {
        if crate::core::draw_context::is_drawing() {
            return Err(mlua::Error::external(
                "gfx.palette_reset re-bakes textures - call it from _init or _update, not _draw",
            ));
        }
        palette::reset_theme().map_err(mlua::Error::external)
    })?;
    gfx_tbl.set("palette_reset", wrap(lua, reset, "gfx.palette_reset", &[])?)?;

    let active = lua.create_function(move |_, ()| Ok(palette::active_name()))?;
    gfx_tbl.set(
        "palette_active",
        wrap(lua, active, "gfx.palette_active", &[])?,
    )?;

    let names = lua.create_function(move |_, ()| Ok(palette::theme_names()))?;
    gfx_tbl.set("palette_names", wrap(lua, names, "gfx.palette_names", &[])?)?;

    let colors = lua.create_function(move |_, name: Option<LuaString>| {
        let name = name.as_ref().map(|s| s.to_string_lossy());
        let pal = match name.as_deref() {
            Some(n) => palette::theme(n).ok_or_else(|| {
                mlua::Error::external(format!("gfx.palette_colors: unknown palette \"{n}\""))
            })?,
            None => {
                if let Some(active) = palette::active_name() {
                    palette::theme(&active).unwrap_or_else(palette::base_snapshot)
                } else {
                    palette::base_snapshot()
                }
            }
        };
        Ok(hex_strings(&pal))
    })?;
    gfx_tbl.set(
        "palette_colors",
        wrap(lua, colors, "gfx.palette_colors", &[])?,
    )?;
    Ok(())
}

/// One palette color from Lua: `0xRRGGBB` integer or `"#rgb"` / `"#rrggbb"`
/// string. Alpha is always 255 — palette slots are opaque; art alpha lives in
/// the art.
fn parse_color(value: LuaValue) -> Result<Color, String> {
    match value {
        LuaValue::Integer(n) => {
            if (0..=0xFFFFFF).contains(&n) {
                Ok(Color::new(
                    ((n >> 16) & 0xFF) as u8,
                    ((n >> 8) & 0xFF) as u8,
                    (n & 0xFF) as u8,
                    255,
                ))
            } else {
                Err(format!(
                    "palette color {n} out of range: use 0xRRGGBB (0..=0xFFFFFF)"
                ))
            }
        }
        LuaValue::String(s) => {
            let text = s.to_string_lossy().trim().to_ascii_lowercase();
            let hex = text.strip_prefix('#').ok_or_else(|| {
                format!("palette color \"{text}\" needs a #rrggbb (or #rgb) form")
            })?;
            match hex.len() {
                6 => {
                    let v = u32::from_str_radix(hex, 16)
                        .map_err(|_| format!("palette color \"{text}\" is not valid hex"))?;
                    Ok(Color::new(
                        ((v >> 16) & 0xFF) as u8,
                        ((v >> 8) & 0xFF) as u8,
                        (v & 0xFF) as u8,
                        255,
                    ))
                }
                3 => {
                    let chars: Vec<char> = hex.chars().collect();
                    let expand = |c: char| -> Result<u8, String> {
                        c.to_digit(16)
                            .map(|d| (d * 17) as u8)
                            .ok_or_else(|| format!("palette color \"{text}\" is not valid hex"))
                    };
                    Ok(Color::new(
                        expand(chars[0])?,
                        expand(chars[1])?,
                        expand(chars[2])?,
                        255,
                    ))
                }
                _ => Err(format!(
                    "palette color \"{text}\" must be #rgb or #rrggbb, not {} hex digits",
                    hex.len()
                )),
            }
        }
        _ => Err("palette colors must be 0xRRGGBB integers or \"#rrggbb\" strings".to_owned()),
    }
}

/// Dense 1..n color array -> slot colors. Slot 1 is `colors[1]` (the 1:1
/// index contract); nils and gaps are rejected so a typo can't silently
/// shift every slot after it.
fn parse_colors(colors: &LuaTable) -> Result<Vec<Color>, String> {
    let mut out = Vec::new();
    for pair in colors.pairs::<LuaValue, LuaValue>() {
        let (key, value) = pair.map_err(|e| format!("palette colors table: {e}"))?;
        let idx = match key {
            LuaValue::Integer(n) => n,
            _ => {
                return Err(format!(
                    "palette colors must be a dense 1..n array (bad key {key:?})"
                ));
            }
        };
        // Compare in Lua's own integer width: mlua::Integer is i64 on the
        // Lua 5.x flavors but i32 on the 32-bit luajit targets (lua_Integer
        // is ptrdiff_t there), so a hard `as i64` on the key would not
        // compile on every flavor.
        if idx != out.len() as mlua::Integer + 1 {
            return Err(format!(
                "palette colors must be a dense 1..n array (expected index {}, got {idx})",
                out.len() + 1
            ));
        }
        out.push(parse_color(value)?);
    }
    if out.is_empty() {
        return Err("palette needs at least one color".to_owned());
    }
    Ok(out)
}

/// Readback form for the editor UI: one `#rrggbb` string per slot.
fn hex_strings(pal: &Palette) -> Vec<String> {
    (1..=pal.len() as i32)
        .map(|slot| {
            let c = pal.lookup(slot);
            format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
        })
        .collect()
}

#[cfg(test)]
mod tests;
