//! core/config/mod.rs (v4.0)
//!
//! Project config: frontmatter > usagi.conf > deprecated `_config()`, merged
//! per-field. Text sources parse once and feed both the pre-script dimension
//! seed and the authoritative resolve.
//!
//! Layout: `parse.rs` turns each source into a `Partial`; `merge.rs` combines
//! them. `Partial` stays here so tests can construct its private fields (same
//! ruling as `InputState` / `FsBacked`).
//!
//! Invariants:
//! - "Unset" stays distinct from "set to default": every `Partial` field is Option.
//! - Only `usagi.conf` warns on bad values / unknown keys.
//! - A broken source falls back to defaults; `_config` errors land in the overlay.

mod merge;
mod parse;

use crate::core::vfs::VirtualFs;
use mlua::prelude::*;

/// Game render dimensions. Travels as a unit through window sizing, RT
/// creation, view transform, capture, and pause layout.
#[derive(Debug, Clone, Copy)]
pub struct Resolution {
    pub w: f32,
    pub h: f32,
}

impl Resolution {
    pub const DEFAULT: Self = Self { w: 320.0, h: 180.0 };
}

impl Default for Resolution {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Default `sprites.png` cell side. Mirrored to Lua as `usagi.SPRITE_SIZE`.
pub const DEFAULT_SPRITE_SIZE: i32 = 16;

/// Retained GIF buffer duration.
pub const DEFAULT_GIF_LENGTH: f32 = 5.0;

#[derive(Debug, Clone)]
pub struct Config {
    /// Display name; `ProjectName` supplies the path-derived fallback.
    pub name: Option<String>,
    /// Integer-only upscale with letterbox bars, vs. fill-with-aspect.
    pub pixel_perfect: bool,
    /// Reverse-DNS persistence namespace. `GameId::resolve` falls back when unset.
    pub game_id: Option<String>,
    /// 1-based `sprites.png` tile for the window icon. `None` = embedded default.
    pub icon: Option<u32>,
    pub resolution: Resolution,
    pub sprite_size: i32,
    /// When false, the whole pause overlay is disabled.
    pub pause_menu: bool,
    /// Auto-pause while the window/tab is unfocused.
    pub pause_on_focus_lost: bool,
    /// Launch default only; a returning player's saved setting wins.
    pub initial_fullscreen: bool,
    pub gif_length: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: None,
            pixel_perfect: false,
            game_id: None,
            icon: None,
            resolution: Resolution::DEFAULT,
            sprite_size: DEFAULT_SPRITE_SIZE,
            pause_menu: true,
            pause_on_focus_lost: true,
            initial_fullscreen: false,
            gif_length: DEFAULT_GIF_LENGTH,
        }
    }
}

/// One source's contribution. Every field optional so unset survives the merge.
/// Defined here for test-visible private fields; parsing lives in `parse.rs`.
#[derive(Debug, Default, Clone)]
struct Partial {
    name: Option<String>,
    pixel_perfect: Option<bool>,
    game_id: Option<String>,
    icon: Option<u32>,
    game_width: Option<f32>,
    game_height: Option<f32>,
    sprite_size: Option<i32>,
    pause_menu: Option<bool>,
    pause_on_focus_lost: Option<bool>,
    initial_fullscreen: Option<bool>,
    gif_length: Option<f32>,
}

/// Parsed text sources, held opaquely by the session so the seed and the
/// authoritative resolve share one read of the files.
#[derive(Debug, Default, Clone)]
pub struct TextSources {
    fm: Partial,
    conf: Partial,
}

impl Config {
    pub fn read_text_sources(vfs: &dyn VirtualFs, warn: bool) -> TextSources {
        TextSources {
            fm: parse::frontmatter_from_vfs(vfs, warn),
            conf: parse::conf_from_vfs(vfs, warn),
        }
    }

    /// Quiet resolve from text alone, for the pre-`load_script` dimension seed.
    pub fn from_text(text: &TextSources) -> Self {
        merge::combine(None, text.conf.clone(), text.fm.clone(), false)
    }

    pub fn resolve(lua: &Lua, text: &TextSources, error_sink: Option<&mut Option<String>>) -> Self {
        merge::combine(
            parse::lua_partial(lua, error_sink),
            text.conf.clone(),
            text.fm.clone(),
            true,
        )
    }

    /// Export/tools path. Boots a throwaway VM only when the script mentions
    /// `_config`; otherwise the text sources are the whole story. Any failure
    /// returns defaults so the caller keeps moving.
    #[cfg(not(target_os = "emscripten"))]
    pub fn read_for_export(script_path: &std::path::Path) -> Self {
        use crate::core::api::{register_data_api, setup_api};
        use crate::core::assets::{install_require, load_script};
        use crate::core::vfs::FsBacked;
        use std::rc::Rc;
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(script_path));
        let text = Self::read_text_sources(vfs.as_ref(), true);
        let has_config = vfs
            .read_script()
            .is_some_and(|b| String::from_utf8_lossy(&b).contains("_config"));
        if !has_config {
            return merge::combine(None, text.conf.clone(), text.fm.clone(), true);
        }
        // Match the runtime: unsafe_new so user `_config()` can use `debug.*`.
        let lua = unsafe { Lua::unsafe_new() };
        if setup_api(&lua, false).is_err()
            || install_require(&lua, vfs.clone()).is_err()
            || register_data_api(&lua, vfs.clone()).is_err()
            || load_script(&lua, vfs.as_ref()).is_err()
        {
            return Self::default();
        }
        Self::resolve(&lua, &text, None)
    }
}

#[cfg(test)]
mod tests;
