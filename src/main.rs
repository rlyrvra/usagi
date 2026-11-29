//! main.rs (v1.20)
//! Usagi: rapid 2D game prototyping with Lua.
//!
//! Module tree + compatibility facade. `main()` delegates to `cli::run()`,
//! which owns CLI parsing, fused-bundle detection, and the web entry.
//!
//! On the web build (target_os = "emscripten") there is no CLI: the JS
//! shell fetches a `.usagi` bundle and writes it to `/game.usagi` in the
//! wasm virtual FS before `main()` runs, and that bundle is executed.

mod cli;
mod core;
mod features;
#[cfg(not(target_os = "emscripten"))]
mod session;

pub use core::error::{Error, Result};
pub use core::effect;
pub use core::pixels;
pub use core::recolor;
pub use core::shader;
pub use core::config;
pub use core::assets;
pub use core::palette;
pub use core::diag;
pub use core::error;
pub use core::input;
pub use core::msg;
pub use core::persistence;
pub use core::persistence::{game_id, keymap, pad_map, project_name, save, settings};
pub use core::vfs;
pub use core::vfs::bundle;
pub use core::platform::render;
pub use core::platform::icon;
pub use core::preprocess;
pub use core::api;
pub use core::assets::font;
pub use core::draw_context;

#[cfg(not(target_os = "emscripten"))]
pub use cli::init;
#[cfg(not(target_os = "emscripten"))]
pub use cli::loveify;
#[cfg(not(target_os = "emscripten"))]
pub use cli::{export, font_bake, macos_app, refresh, templates, update};

#[cfg(not(target_os = "emscripten"))]
pub use features::capture;
#[cfg(not(target_os = "emscripten"))]
pub use features::launcher;
pub use features::menu_items;
pub use features::pause;
#[cfg(not(target_os = "emscripten"))]
pub use features::tools;

use std::process::ExitCode;
fn main() -> ExitCode {
    cli::run()
}