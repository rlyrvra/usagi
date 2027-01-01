//! core/pixels/mod.rs (v4.0)
//!
//! CPU-side pixel buffers backing `gfx.get_px` (screen) and
//! `gfx.get_spr_px` / `gfx.get_img_px` (sprite/image). Top-down row-major
//! so callers sample by (x, y) without thinking about OpenGL's bottom-up
//! framebuffer convention.
//!
//! Read contract: out-of-bounds, missing snapshot, invalid sprite index,
//! and fully transparent pixels all return four nils. Alpha-0 reads as
//! "no pixel here" rather than its (typically black) backing RGB, matching
//! the alpha-keyed draw path.

use sola_raylib::prelude::*;

pub struct Pixels {
    pub width: i32,
    pub height: i32,
    data: Vec<Color>,
}

impl Pixels {
    /// A zero-sized placeholder: the library rebuilds move mirrors out via
    /// `mem::replace`, and the replaced shell must hold something valid.
    pub fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            data: Vec::new(),
        }
    }

    /// Reads a render texture back from the GPU, flipping vertically so
    /// (0,0) is top-left. `None` on readback failure.
    pub fn from_render_texture(rt: &RenderTexture2D) -> Option<Self> {
        let mut image = rt.texture().load_image().ok()?;
        image.flip_vertical();
        Some(Self::from_image(&image))
    }

    pub fn from_image(image: &Image) -> Self {
        Self {
            width: image.width,
            height: image.height,
            data: image.get_image_data().to_vec(),
        }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.data.get(idx).copied()
    }

    /// Replaces every pixel through `f` in place. Used by the whole-palette
    /// theme re-bake (P2.13): one pass, no reallocation, the CPU mirror stays
    /// in sync with what gets uploaded to the GPU.
    pub fn map_in_place(&mut self, mut f: impl FnMut(Color) -> Color) {
        for c in &mut self.data {
            *c = f(*c);
        }
    }

    /// RGBA byte stream in row-major order — the layout `UpdateTexture`
    /// expects for an R8G8B8A8 texture. Allocates; call once per re-bake.
    pub fn as_rgba_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 4);
        for c in &self.data {
            out.extend_from_slice(&[c.r, c.g, c.b, c.a]);
        }
        out
    }
}

/// (r, g, b, 1-based palette index). All `None` on any miss path; the Lua
/// bridge surfaces that as four nil returns.
pub type LuaPixel = (Option<i32>, Option<i32>, Option<i32>, Option<i32>);

pub const NIL_PIXEL: LuaPixel = (None, None, None, None);

fn color_to_lua(c: Color) -> LuaPixel {
    (
        Some(c.r as i32),
        Some(c.g as i32),
        Some(c.b as i32),
        crate::core::palette::index_of(c.r, c.g, c.b),
    )
}

/// `gfx.get_px(x, y)`: reads the most recent completed frame snapshot.
/// No snapshot yet (first frame) or out-of-bounds returns all nils.
/// Floats round to nearest int.
pub fn read_screen(snapshot: Option<&Pixels>, x: f32, y: f32) -> LuaPixel {
    let xi = x.round() as i32;
    let yi = y.round() as i32;
    snapshot
        .and_then(|p| p.get(xi, yi))
        .map(color_to_lua)
        .unwrap_or(NIL_PIXEL)
}

/// `gfx.get_spr_px(idx, x, y)`: resolves a 1-based sprite index plus
/// in-cell (x, y) into a sheet coordinate. All nils on any miss or on a
/// fully transparent pixel.
pub fn read_sprite(snapshot: Option<&Pixels>, cell: i32, idx: i32, x: f32, y: f32) -> LuaPixel {
    let Some(pixels) = snapshot else {
        return NIL_PIXEL;
    };
    if idx < 1 || cell < 1 {
        return NIL_PIXEL;
    }
    let xi = x.round() as i32;
    let yi = y.round() as i32;
    if xi < 0 || yi < 0 || xi >= cell || yi >= cell {
        return NIL_PIXEL;
    }
    let cols = pixels.width / cell;
    if cols <= 0 {
        return NIL_PIXEL;
    }
    let idx0 = idx - 1;
    let col = idx0 % cols;
    let row = idx0 / cols;
    if row * cell >= pixels.height {
        return NIL_PIXEL;
    }
    match pixels.get(col * cell + xi, row * cell + yi) {
        Some(c) if c.a > 0 => color_to_lua(c),
        _ => NIL_PIXEL,
    }
}

/// `gfx.get_img_px(name, x, y)`: samples a named `sprites/<name>.png`.
/// Alpha-keyed the same way as `read_sprite`.
pub fn read_image_px(pixels: Option<&Pixels>, x: f32, y: f32) -> LuaPixel {
    let Some(pixels) = pixels else {
        return NIL_PIXEL;
    };
    let xi = x.round() as i32;
    let yi = y.round() as i32;
    match pixels.get(xi, yi) {
        Some(c) if c.a > 0 => color_to_lua(c),
        _ => NIL_PIXEL,
    }
}

#[cfg(test)]
mod tests;
