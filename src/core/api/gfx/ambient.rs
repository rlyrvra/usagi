//! core/api/gfx/ambient.rs (v1.0)
//!
//! The usagi_shapes wave-2 ambient Draw kinds: `beam`, `aura`, `fire`,
//! `smoke`, `water`, `rain`, `snow`, `starfield`. Every function is one
//! call, one complete result — no emitter objects, no cleanup, no seeds.
//!
//! The design rules these honor (docs/0112):
//! - **Deterministic, engine-owned motion.** There is no RNG here at all:
//!   every animation is a pure function of the engine clock plus a
//!   per-element constant phase, so two sessions at the same elapsed time
//!   render the same frame and a live reload cannot jump.
//! - **One mesh per shape where alpha matters.** Fills that overlap at
//!   alpha < 1 stack deliberately (the flame layers read as layered fire),
//!   but each layer itself is flat disc draws — the seams are the look.
//! - **Angles are radians, 0 = +x, positive sweeps clockwise on screen.**
//!
//! All draws flow through `with_draw`, so calling them outside `_draw` is
//! a catchable Lua error.

use super::paths::fill_polygon;
use super::{GfxCtx, shape_color};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use crate::core::palette::color;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

/// The texture-mode draw handle the whole gfx layer renders through (same
/// alias as paths.rs / fx.rs).
type DrawHandle<'a> = sola_raylib::prelude::RaylibTextureMode<'a, sola_raylib::RaylibHandle>;

/// Hashes an integer into 0..1, deterministically. The weather and star
/// fields place their elements from this — no RNG state anywhere, so a
/// reload replays the exact same sky.
fn hash01(i: u32) -> f32 {
    let x = i.wrapping_mul(2654435761).rotate_right(9);
    (x & 0xFFFF) as f32 / 65535.0
}

/// Lerp between two palette slots' RGB toward white/black. `light` pushes
/// the color toward true white (the shading-from-one-color rule's light
/// step), `dark` toward black. The alpha rides on top, clamped 0..1.
pub(super) fn shade(idx: i32, light: f32, dark: f32, alpha: f32) -> Color {
    let mut c = color(idx);
    let to_white = light.clamp(0.0, 1.0);
    let to_black = dark.clamp(0.0, 1.0);
    c.r = (c.r as f32 + (255.0 - c.r as f32) * to_white) as u8;
    c.g = (c.g as f32 + (255.0 - c.g as f32) * to_white) as u8;
    c.b = (c.b as f32 + (255.0 - c.b as f32) * to_white) as u8;
    c.r = (c.r as f32 * (1.0 - to_black)) as u8;
    c.g = (c.g as f32 * (1.0 - to_black)) as u8;
    c.b = (c.b as f32 * (1.0 - to_black)) as u8;
    c.a = (255.0 * alpha.clamp(0.0, 1.0)) as u8;
    c
}

// ---------------------------------------------------------------------------
// Full-screen weather + starfield (screen space, res-clamped)
// ---------------------------------------------------------------------------

/// `gfx.rain(amount)`: slanted streaks falling down-left, wrapping the
/// game resolution. `amount` clamps to 1..=220.
fn draw_rain(d: &mut DrawHandle<'_>, amount: u32, res: (f32, f32), now: f32) {
    let (w, h) = res;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let n = amount.clamp(1, 220);
    let tint = shade(7, 0.0, 0.0, 0.55); // light gray streaks
    for i in 0..n {
        let h1 = hash01(i * 2 + 1);
        let h2 = hash01(i * 2);
        let speed = 150.0 + h2 * 110.0;
        let x0 = (h1 * w - now * 34.0).rem_euclid(w);
        let y0 = (h2 * h + now * speed).rem_euclid(h);
        let x = x0.round() as i32;
        let y = y0.round() as i32;
        d.draw_line(x, y, x + 2, y + 9, tint);
    }
}

/// `gfx.snow(amount)`: drifting flakes with a per-flake sine sway,
/// wrapping the game resolution. `amount` clamps to 1..=160.
fn draw_snow(d: &mut DrawHandle<'_>, amount: u32, res: (f32, f32), now: f32) {
    let (w, h) = res;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let n = amount.clamp(1, 160);
    for i in 0..n {
        let h1 = hash01(i * 3 + 1);
        let h2 = hash01(i * 3 + 2);
        let h3 = hash01(i * 3);
        let fall = 24.0 + h3 * 34.0;
        let x = (h1 * w + f32::sin(now * 0.9 + i as f32) * 16.0 + now * 10.0).rem_euclid(w);
        let y = (h2 * h + now * fall).rem_euclid(h);
        let r = if h3 > 0.72 { 2.0 } else { 1.0 };
        let tint = shade(8, 0.0, 0.0, 0.85); // white flakes
        d.draw_circle_v(Vector2::new(x, y), r, tint);
    }
}

/// `gfx.starfield(speed)`: three parallax layers scrolling left, brighter
/// and sparser in front. `speed` = base px/s (negative scrolls right).
fn draw_starfield(d: &mut DrawHandle<'_>, speed: f32, res: (f32, f32), now: f32) {
    let (w, h) = res;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    const LAYERS: u32 = 3;
    for layer in 0..LAYERS {
        let count = 26 - layer * 9; // 26 / 17 / 8
        let depth = 0.35 + layer as f32 * 0.5; // back layers crawl
        let alpha = 0.4 + layer as f32 * 0.3;
        let size = if layer == 0 { 1 } else { 2 };
        let tint = shade(8, 0.0, 0.0, alpha);
        for i in 0..count {
            let h1 = hash01((layer + 1) * 67 + i * 2 + 1);
            let h2 = hash01((layer + 1) * 67 + i * 2);
            let x = (h1 * w + now * speed * depth).rem_euclid(w);
            let y = h2 * h * 0.96; // stars keep off the very bottom row
            d.draw_rectangle(x.round() as i32, y.round() as i32, size, size, tint);
        }
    }
}

// ---------------------------------------------------------------------------
// The Lua surface
// ---------------------------------------------------------------------------

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    const T: &str = "number";
    let clock = Rc::clone(ctx.clock);
    let res = ctx.res;

    // -- effect-adjacent ambients (clock-driven, world space) ---------------
    let clock_beam = Rc::clone(&clock);
    let beam = lua.create_function(
        move |_, (x1, y1, x2, y2, width, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint_base = shape_color(c, a);
            with_draw(|d| {
                let pulse = 0.7 + 0.3 * ((clock_beam.get() as f32) * 18.0).sin();
                if width > 0.0 {
                    let mut body = tint_base;
                    body.a = (body.a as f32 * 0.4 * pulse) as u8;
                    d.draw_line_ex(Vector2::new(x1, y1), Vector2::new(x2, y2), width, body);
                    let mut core = tint_base;
                    core.a = (core.a as f32 * pulse) as u8;
                    d.draw_line_ex(
                        Vector2::new(x1, y1),
                        Vector2::new(x2, y2),
                        (width * 0.35).max(1.0),
                        core,
                    );
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "beam",
        wrap(lua, beam, "gfx.beam", &[T, T, T, T, T, T, "any"])?,
    )?;

    let clock_aura = Rc::clone(&clock);
    let aura = lua.create_function(
        move |_, (x, y, radius, c, a): (f32, f32, f32, i32, Option<f32>)| {
            let tint_base = shape_color(c, a);
            with_draw(|d| {
                if radius > 0.0 {
                    let now = clock_aura.get() as f32;
                    // Faint core + ring, then the orbiting orbs.
                    let mut core = tint_base;
                    core.a = (core.a as f32 * 0.3) as u8;
                    d.draw_circle_v(Vector2::new(x, y), radius * 0.35, core);
                    let mut ring = tint_base;
                    ring.a = (ring.a as f32 * 0.3) as u8;
                    d.draw_ring(
                        Vector2::new(x, y),
                        radius * 0.92,
                        radius,
                        0.0,
                        360.0,
                        40,
                        ring,
                    );
                    for i in 0..6u32 {
                        let ang = now * 1.8 + i as f32 * std::f32::consts::TAU / 6.0;
                        let r = radius * (0.85 + 0.15 * (now * 2.3 + i as f32).sin());
                        let px = x + ang.cos() * r;
                        let py = y + ang.sin() * r;
                        let orb_r = 2.5 + 1.5 * (now * 3.0 + i as f32).sin().abs();
                        let mut orb = tint_base;
                        orb.a = (orb.a as f32 * 0.9) as u8;
                        d.draw_circle_v(Vector2::new(px, py), orb_r, orb);
                    }
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set("aura", wrap(lua, aura, "gfx.aura", &[T, T, T, T, "any"])?)?;

    // -- living flame: three layered blob bands, deterministic phases -------
    let clock_fire = Rc::clone(&clock);
    let fire = lua.create_function(
        move |_, (x, y, w, h, a): (f32, f32, f32, f32, Option<f32>)| {
            let base_alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                if w > 0.0 && h > 0.0 {
                    let now = clock_fire.get() as f32;
                    // Layer 0 = red base, 1 = orange body, 2 = yellow core.
                    // Blobs cycle bottom-up; each has a constant phase so
                    // the flame is a pure function of the clock.
                    for layer in 0..3u32 {
                        let (idx, alpha, shrink) = match layer {
                            0 => (9, 0.45, 0.0),
                            1 => (10, 0.6, 0.22),
                            _ => (11, 0.75, 0.4),
                        };
                        let tint = shade(idx, 0.0, 0.0, alpha * base_alpha);
                        for i in 0..6u32 {
                            let phase = now * 2.0 + i as f32 * 1.7 + layer as f32 * 2.3;
                            let p = phase.fract();
                            let yy = y + h - p * h * (1.0 - shrink * 0.35);
                            let xx = x
                                + w * (i as f32 + 0.5) / 6.0
                                + (phase * 3.0 + i as f32 * 2.1).sin() * w * 0.06;
                            let r = (w / 6.0) * (0.9 - 0.45 * p) * (1.0 - shrink);
                            if r > 0.5 {
                                d.draw_circle_v(Vector2::new(xx, yy), r, tint);
                            }
                        }
                    }
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set("fire", wrap(lua, fire, "gfx.fire", &[T, T, T, T, "any"])?)?;

    // -- smoke plume: puffs rise, grow and fade on the clock ----------------
    let clock_smoke = Rc::clone(&clock);
    let smoke = lua.create_function(move |_, (x, y, size, a): (f32, f32, f32, Option<f32>)| {
        let base_alpha = a.unwrap_or(1.0);
        with_draw(|d| {
            if size > 0.0 {
                let now = clock_smoke.get() as f32;
                for i in 0..7u32 {
                    let phase = now * 0.9 + i as f32 * 0.37;
                    let p = phase.fract();
                    let yy = y - p * size;
                    let xx = x + (phase * 2.2 + i as f32 * 2.6).sin() * size * 0.18;
                    let r = size * 0.16 * (0.4 + p * 0.9);
                    let tint = shade(6, 0.0, 0.0, (1.0 - p) * 0.5 * base_alpha);
                    if r > 0.5 {
                        d.draw_circle_v(Vector2::new(xx, yy), r, tint);
                    }
                }
            }
        })?;
        Ok(())
    })?;
    gfx_tbl.set("smoke", wrap(lua, smoke, "gfx.smoke", &[T, T, T, "any"])?)?;

    // -- water: sine surface over a translucent body + drifting glints ------
    let clock_water = Rc::clone(&clock);
    let water = lua.create_function(
        move |_, (x, y, w, h, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let base_alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                if w > 0.0 && h > 0.0 {
                    let now = clock_water.get() as f32;
                    let surf = |gx: f32| y + (gx * 0.08 + now * 2.4).sin() * 1.6;
                    // Body: surface samples down to the flat floor, one mesh.
                    let mut body: Vec<Vector2> = Vec::with_capacity(42);
                    let steps = 20;
                    for k in 0..=steps {
                        let gx = x + w * k as f32 / steps as f32;
                        body.push(Vector2::new(gx, surf(gx)));
                    }
                    body.push(Vector2::new(x + w, y + h));
                    body.push(Vector2::new(x, y + h));
                    fill_polygon(d, &body, shade(c, 0.0, 0.1, 0.6 * base_alpha));
                    // Glints: four bright dashes drifting under the surface.
                    for i in 0..4u32 {
                        let gx = x + ((now * 0.13 + i as f32 * 0.29).fract()) * w;
                        let gy = surf(gx) + 3.0 + (i % 2) as f32 * 4.0;
                        d.draw_line_ex(
                            Vector2::new(gx, gy),
                            Vector2::new(gx + 5.0, gy),
                            1.5,
                            shade(c, 0.55, 0.0, 0.6 * base_alpha),
                        );
                    }
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "water",
        wrap(lua, water, "gfx.water", &[T, T, T, T, T, "any"])?,
    )?;

    // -- full-screen weather (screen space over the game res) ---------------
    let clock_rain = Rc::clone(&clock);
    let rain = lua.create_function(move |_, (amount,): (u32,)| {
        with_draw(|d| {
            draw_rain(d, amount, res, clock_rain.get() as f32);
        })?;
        Ok(())
    })?;
    gfx_tbl.set("rain", wrap(lua, rain, "gfx.rain", &["number"])?)?;

    let clock_snow = Rc::clone(&clock);
    let snow = lua.create_function(move |_, (amount,): (u32,)| {
        with_draw(|d| {
            draw_snow(d, amount, res, clock_snow.get() as f32);
        })?;
        Ok(())
    })?;
    gfx_tbl.set("snow", wrap(lua, snow, "gfx.snow", &["number"])?)?;

    let clock_stars = Rc::clone(&clock);
    let starfield = lua.create_function(move |_, (speed,): (f32,)| {
        with_draw(|d| {
            draw_starfield(d, speed, res, clock_stars.get() as f32);
        })?;
        Ok(())
    })?;
    gfx_tbl.set("starfield", wrap(lua, starfield, "gfx.starfield", &[T])?)?;

    Ok(())
}
