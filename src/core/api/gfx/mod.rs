//! core/api/gfx/mod.rs (v1.2)
//!
//! The `gfx` Lua surface, split by concern: `query` (CPU pixel readers and image
//! metadata), `shape` (clear + geometric draws), `text`, `draw` (sprite/image),
//! and `swap` (palette-swapped copies).
//!
//! Draw closures reach the frame's render target through
//! `core::draw_context::with_draw`; outside `_draw` that raises a catchable Lua
//! error. Readers touch CPU mirrors only, so they work from `_init`.
//!
//! Invariants:
//! - `wrap`'s type list covers the required args; optional trailing alpha is
//!   left to mlua's `Option` conversion.
//! - Palette slot 0 is true white, the identity tint; `tinted` scales alpha only.
//! - Recolor views are non-owning and must be drawn within the frame.
//! - The helpers below are private to this module. The concern files reach them
//!   through descendant-module privacy, so no visibility widening is needed.

use crate::core::assets::{SpriteLibrary, SpriteSheet};
use crate::core::lua::wrap;
use crate::core::palette::color;
use crate::core::pixels::Pixels;
use crate::core::recolor::{RecolorCache, SwapMap};
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod ambient;
mod buffer;
mod draw;
mod faux3;
pub(crate) mod fx;
mod g3d;
mod gpu;
mod palette;
pub(crate) mod particles;
mod paths;
mod query;
mod rlgl;
mod shape;
pub(crate) mod sprite_shader;
mod swap;
pub(crate) mod target;
mod text;
pub(crate) mod vb;

/// Shared handles the gfx registrations close over. Bundled so the registration
/// signatures stay under clippy's arity threshold.
pub(crate) struct GfxCtx<'a> {
    pub sprites: &'a Rc<RefCell<SpriteSheet>>,
    pub images: &'a Rc<RefCell<SpriteLibrary>>,
    pub recolor: &'a Rc<RefCell<RecolorCache>>,
    pub screen_pixels: &'a Rc<RefCell<Option<Pixels>>>,
    pub screen_px_used: &'a Rc<Cell<bool>>,
    pub last_clear: &'a Rc<Cell<i32>>,
    pub thread: &'a RaylibThread,
    pub font: &'static Font,
    pub sprite_size: i32,
    /// The engine clock (the `usagi.elapsed` source, updated once per frame
    /// before `_update`). The shader particle pool stamps spawn births and
    /// drive times from it — one home for the fact, read-only everywhere
    /// else.
    pub clock: &'a Rc<Cell<f64>>,
    /// The game RT bounds, in game pixels. Boot-fixed per session (the
    /// resolution cannot change mid-run), used by `gfx.clip_begin`'s clamp.
    pub res: (f32, f32),
    /// The named render-target registry (P3.1). Shared with the session,
    /// which drains creation requests with the live handle per frame.
    pub targets: &'a crate::core::api::gfx::target::SharedTargets,
    /// The per-sprite shader pool (P3.3). Shared with the session, which
    /// drains load requests with the live handle per frame.
    pub sprite_shaders: &'a crate::core::api::gfx::sprite_shader::SharedSpriteShaders,
    /// The usagi_shapes effect store (Fire/Follow). Shared with the session,
    /// which renders (and prunes) it inside the frame's draw scope, after
    /// the game's `_draw` returns.
    pub fx: &'a Rc<RefCell<fx::FxStore>>,
}

/// Registers the whole `gfx` surface. Each concern owns its own closures.
pub(crate) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    query::register(lua, gfx_tbl, ctx)?;
    shape::register(lua, gfx_tbl, ctx)?;
    paths::register(lua, gfx_tbl, ctx)?;
    text::register(lua, gfx_tbl, ctx)?;
    draw::register(lua, gfx_tbl, ctx)?;
    // Engine-owned draw buffers, both backends (see buffer.rs for the
    // safety model and the per-backend fill paths).
    buffer::register(lua, gfx_tbl, ctx)?;
    // GPU compute + batch draw surface (see gpu.rs for the platform story):
    // identical Lua surface on every target, GPU work itself is desktop
    // Windows/Linux only (GL 4.3).
    gpu::register(lua, gfx_tbl, ctx)?;
    // Shader particle pool (see particles.rs for the platform story):
    // desktop GL 3.3+ gets the vertex-shader simulation, has_compute adds
    // the attractor layer, stub targets degrade via catchable errors.
    particles::register(lua, gfx_tbl, ctx)?;
    swap::register(lua, gfx_tbl, ctx)?;
    // Whole-palette theme swaps (P2.13): registry + switch closures (the
    // GfxCtx-free headless-bindable surface) plus the session's texture
    // re-bake hook install.
    palette::register(lua, gfx_tbl, ctx)?;
    // usagi_shapes effects (docs/usagi_shapes.md): Draw kinds register
    // stateless closures; Fire/Follow share the session-owned store. The
    // ctx carries the image library the shatter spawn reads dims from.
    fx::register(lua, gfx_tbl, ctx)?;
    // The wave-2 ambients (beam/aura/fire/smoke/water/rain/snow/starfield):
    // clock-driven procedural draws, screen-space weather pinned to res.
    ambient::register(lua, gfx_tbl, ctx)?;
    // The wave-3 faux 3D (iso_box/iso_pyramid/cylinder/cone): one color,
    // the engine picks the face shades.
    faux3::register(lua, gfx_tbl, ctx)?;
    // The wave-4 true 3D: the `g3d` global table (mode-3D draws into the
    // game RT against the session camera).
    let g3d_tbl = lua.create_table()?;
    g3d::register(lua, &g3d_tbl, ctx)?;
    lua.globals().set("g3d", g3d_tbl)?;
    register_clip(lua, gfx_tbl, ctx.res)?;
    target::register_targets(lua, gfx_tbl, ctx.targets)?;
    sprite_shader::register_sprite_shaders(lua, gfx_tbl, ctx.sprite_shaders)?;
    Ok(())
}

/// Registers `gfx.clip_begin` / `gfx.clip_end` (v1: stack depth 1, main RT
/// only). State lives in draw_context so the frame-end auto-close rides the
/// DrawScope drop. Split from `register` so headless tests can bind the
/// closures without a GfxCtx (no font, no sprite library).
pub(crate) fn register_clip(lua: &Lua, gfx_tbl: &LuaTable, res: (f32, f32)) -> LuaResult<()> {
    crate::core::draw_context::clip_set_bounds(res.0, res.1);
    let clip_begin = lua.create_function(move |_, (x, y, w, h): (f32, f32, f32, f32)| {
        crate::core::draw_context::clip_begin(x, y, w, h)
    })?;
    gfx_tbl.set(
        "clip_begin",
        wrap(
            lua,
            clip_begin,
            "gfx.clip_begin",
            &["number", "number", "number", "number"],
        )?,
    )?;
    let clip_end = lua.create_function(move |_, ()| crate::core::draw_context::clip_end())?;
    gfx_tbl.set("clip_end", wrap(lua, clip_end, "gfx.clip_end", &[])?)?;
    Ok(())
}

/// Multiplies a 0..1 alpha into a palette color's alpha channel. Clamped so an
/// out-of-range value can't push the byte arithmetic out of u8 range.
fn tinted(tint_idx: i32, alpha: f32) -> Color {
    let mut c = color(tint_idx);
    c.a = (c.a as f32 * alpha.clamp(0.0, 1.0)) as u8;
    c
}

/// Resolves the optional trailing alpha (0..1, `nil` = opaque) shared by every
/// gfx draw, so opacity is a uniform trailing param across the surface.
fn shape_color(idx: i32, alpha: Option<f32>) -> Color {
    match alpha {
        Some(a) => tinted(idx, a),
        None => color(idx),
    }
}

/// Diagnosable batch-entry reads (3_3_7 field report). The `*_batch` fns walk
/// caller-built Lua entry tables directly, so a dirty list surfaced as mlua's
/// bare `error converting Lua nil to i32` — naming neither the gfx fn, the
/// entry index, nor the field; attributing it cost a whole investigation
/// (kwak's pooled run lists grew stale cross-kind entries). Every batch entry
/// read goes through these wrappers: same behavior, but the error names the
/// call site, so the log alone pins the offending game-side list.
#[inline]
fn fe<T: FromLua>(fname: &str, entry: usize, field: usize, e: &LuaTable) -> LuaResult<T> {
    e.raw_get(field).map_err(|err| {
        mlua::Error::external(format!("{fname}: entry {entry} field {field}: {err}"))
    })
}

/// The entry-table fetch itself (an array hole in the caller's list).
#[inline]
fn fe_entry(fname: &str, entry: usize, entries: &LuaTable) -> LuaResult<LuaTable> {
    entries
        .raw_get(entry)
        .map_err(|err| mlua::Error::external(format!("{fname}: entry {entry}: {err}")))
}

/// Context wrapper for reads that keep their own typed turbofish (paths.rs).
#[inline]
fn fe_err(fname: &str, e: &LuaTable, field: usize, err: LuaError) -> LuaError {
    mlua::Error::external(format!(
        "{fname}: entry field {field} (type {:?}): {err}",
        e.raw_get::<mlua::Value>(field)
            .map(|v| v.type_name())
            .unwrap_or("gone")
    ))
}

/// 1-based sprite index → `(col, row, cell)` on the loaded sheet. `None` for
/// out-of-range or no sheet.
fn cell_for(tex: &Texture2D, idx: i32, cell: i32) -> Option<(i32, i32, i32)> {
    if idx < 1 || cell < 1 {
        return None;
    }
    let cols = tex.width / cell;
    if cols <= 0 {
        return None;
    }
    let idx0 = idx - 1;
    let col = idx0 % cols;
    let row = idx0 / cols;
    if row * cell >= tex.height {
        return None;
    }
    Some((col, row, cell))
}

/// Lua `{[from_slot]=to_slot}` → deterministic `BTreeMap`. Integer keys and
/// values are required; a bad pair raises through wrap's Lua error path rather
/// than silently no-opping. An empty table is valid (plain draw).
fn parse_swaps(tbl: &LuaTable) -> LuaResult<SwapMap> {
    let mut map = SwapMap::new();
    for pair in tbl.pairs::<i32, i32>() {
        let (from, to) = pair?;
        map.insert(from, to);
    }
    Ok(map)
}

/// `(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation_rad, tint, alpha)`.
type SsprExArgs = (
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    bool,
    bool,
    f32,
    i32,
    f32,
);

/// `(idx, x, y, flip_x, flip_y, rotation_rad, tint, alpha)`.
type SprExArgs = (i32, f32, f32, bool, bool, f32, i32, f32);

#[cfg(test)]
mod fe_tests {
    //! The diagnosable batch-entry reads (3_3_7 field report): a dirty
    //! caller-side list must name the gfx fn, the entry index and the field,
    //! not mlua's bare `error converting Lua nil to i32`.

    use super::{fe, fe_entry, fe_err};

    fn table(lua: &mlua::Lua, src: &str) -> mlua::prelude::LuaTable {
        lua.load(src).eval().unwrap()
    }

    #[test]
    fn fe_names_fn_entry_and_field_on_a_nil_field() {
        let lua = mlua::Lua::new();
        let e = table(&lua, "{10, 10, 30, 10, 2}");
        let err = fe::<f32>("gfx.lines_ex", 2, 6, &e).err().unwrap();
        let msg = err.to_string();
        assert!(msg.contains("gfx.lines_ex"), "fn name missing: {msg}");
        assert!(msg.contains("entry 2"), "entry index missing: {msg}");
        assert!(msg.contains("field 6"), "field index missing: {msg}");
    }

    #[test]
    fn fe_passes_a_missing_alpha_through_as_none() {
        // Alpha is Option<f32>: nil is legitimate (opaque), never an error —
        // the dirty-entry errors must fire on REQUIRED fields only.
        let lua = mlua::Lua::new();
        let e = table(&lua, "{10, 10, 30, 10, 2}");
        let a: Option<f32> = fe("gfx.lines_ex", 1, 6, &e).unwrap();
        assert_eq!(a, None);
    }

    #[test]
    fn fe_entry_names_the_array_hole() {
        let lua = mlua::Lua::new();
        // {t1, nil, t3} built at runtime: constructor holes are
        // border-ambiguous, so assign explicitly.
        let t: mlua::prelude::LuaTable = lua.create_table().unwrap();
        let t1: mlua::prelude::LuaTable = lua.load("{5, 5, 1, 1}").eval().unwrap();
        let t3: mlua::prelude::LuaTable = lua.load("{8, 8, 1, 1}").eval().unwrap();
        t.raw_set(1, t1).unwrap();
        t.raw_set(3, t3).unwrap();
        let err = fe_entry("gfx.pxs", 2, &t).err().unwrap();
        let msg = err.to_string();
        assert!(msg.contains("gfx.pxs"), "fn name missing: {msg}");
        assert!(msg.contains("entry 2"), "hole index missing: {msg}");
    }

    #[test]
    fn fe_err_names_the_field_and_the_stored_type() {
        let lua = mlua::Lua::new();
        let e = table(&lua, "{282, 235, 1, 10, 1}");
        let err = e.raw_get::<i32>(6).unwrap_err();
        let wrapped = fe_err("gfx.lines_ex", &e, 6, err).to_string();
        assert!(
            wrapped.contains("gfx.lines_ex"),
            "fn name missing: {wrapped}"
        );
        assert!(wrapped.contains("field 6"), "field missing: {wrapped}");
        assert!(wrapped.contains("nil"), "stored type missing: {wrapped}");
    }
}
