//! session/helpers.rs (v1.1)
//!
//! Shared session utilities: config-to-Lua dimension seeding, the initial
//! window-scale fit, the RT blend-mode pair, and palette loading.
//!
//! The blend pair is load-bearing: raylib's default blend multiplies texture
//! alpha, which darkens semi-transparent draws into the RT. `begin_rt_blend`
//! switches to separate factors (color blends normally, RT alpha stays
//! opaque); `end_rt_blend` restores the default. Both call ffi directly
//! because sola-raylib doesn't expose these entry points yet.

use crate::core::config::Config;
#[cfg(not(target_os = "emscripten"))]
use crate::core::config::Resolution;
use crate::core::vfs::VirtualFs;
use mlua::prelude::*;

/// Fraction of the monitor the initial window aims to fill.
/// (Native window setup only — web has no window to size, android hands
/// the display-relative scale to the glue; see lifecycle.rs.)
#[cfg(not(target_os = "emscripten"))]
const INITIAL_WINDOW_FRACTION: f32 = 0.66;
/// Nudge before flooring so a near-integer fit (639px reported for a 640px 2x
/// window) doesn't drop a whole scale step.
#[cfg(not(target_os = "emscripten"))]
const FIT_EPSILON: f32 = 0.05;

/// Largest integer scale of `res` fitting within `INITIAL_WINDOW_FRACTION` of
/// the monitor. Never below 1; the caller maximizes when the game overflows.
#[cfg(not(target_os = "emscripten"))]
pub(super) fn initial_window_scale(res: Resolution, monitor_w: i32, monitor_h: i32) -> u32 {
    let fit_w = (monitor_w as f32 * INITIAL_WINDOW_FRACTION / res.w + FIT_EPSILON).floor() as i32;
    let fit_h = (monitor_h as f32 * INITIAL_WINDOW_FRACTION / res.h + FIT_EPSILON).floor() as i32;
    fit_w.min(fit_h).max(1) as u32
}

/// SAFETY: raylib render state is global and single-threaded; these entry
/// points take no handle. Every begin must pair with an end before the RT
/// borrow ends.
pub(super) fn begin_rt_blend() {
    use sola_raylib::ffi;
    unsafe {
        ffi::rlSetBlendFactorsSeparate(
            ffi::RL_SRC_ALPHA as i32,
            ffi::RL_ONE_MINUS_SRC_ALPHA as i32,
            ffi::RL_ONE as i32,
            ffi::RL_ONE_MINUS_SRC_ALPHA as i32,
            ffi::RL_FUNC_ADD as i32,
            ffi::RL_FUNC_ADD as i32,
        );
        ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM_SEPARATE as i32);
    }
}

pub(super) fn end_rt_blend() {
    unsafe { sola_raylib::ffi::EndBlendMode() }
}

/// Installs the project's optional `palette.png` as the active palette.
/// Missing keeps the default; malformed logs and keeps it too — a bad palette
/// must never refuse to start a session.
pub(crate) fn load_palette_from_vfs(vfs: &dyn VirtualFs) {
    let Some(bytes) = vfs.read_palette() else {
        return;
    };
    match crate::core::palette::Palette::from_image_bytes(&bytes) {
        Ok(p) => {
            let n = p.len();
            // The base pins for `gfx.palette_reset` / registry clears: art is
            // authored against the boot palette, so that is what a reset
            // returns to.
            crate::core::palette::set_base(p.clone());
            crate::core::palette::set_active(p);
            crate::msg::info!(
                "loaded palette.png ({n} color{})",
                if n == 1 { "" } else { "s" }
            );
        }
        Err(e) => {
            crate::msg::warn!("palette.png: {e}; using default Pico-8 palette");
        }
    }
}

/// Mirrors resolved dimensions into `usagi.GAME_W/GAME_H/SPRITE_SIZE`. Runs
/// pre-script from the text-config seed, then again from `install_game_apis`
/// with the fully-resolved config.
pub(super) fn seed_dimensions(lua: &Lua, config: &Config) -> crate::Result<()> {
    let usagi_tbl: LuaTable = lua.globals().get("usagi")?;
    usagi_tbl.set("GAME_W", config.resolution.w)?;
    usagi_tbl.set("GAME_H", config.resolution.h)?;
    usagi_tbl.set("SPRITE_SIZE", config.sprite_size)?;
    Ok(())
}
