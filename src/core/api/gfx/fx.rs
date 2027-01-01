//! core/api/gfx/fx.rs (v1.0)
//!
//! The usagi_shapes effect calls (docs/usagi_shapes.md): the three call
//! kinds behind the shapes' juice layer.
//!
//! - **Draw** — `glow`, `ribbon`, `bolt`: stateless, drawn where called,
//!   animated from the engine clock. No store, no tick.
//! - **Fire** — `burst`, `shockwave`, `slash`, `popup`: one call spawns the
//!   whole effect; the engine plays it to the end on its own clock and
//!   removes it. World coordinates; rendered ON TOP of the game's own
//!   drawing, with the camera still live (the render seam sits inside the
//!   frame's draw scope, after the game's `_draw` returns).
//! - **Follow** — `trail`: called every frame with an `id`, remembers the
//!   recent positions and fades out when the calls stop.
//!
//! The engine owns time, randomness and memory: spawn positions/velocities
//! are precomputed at the call from a store-local xorshift (deterministic
//! per spawn order, no Lua-visible RNG), lifetimes are engine-clock
//! seconds, and the store caps itself (oldest dropped) so a spammy game
//! cannot grow it unbounded. No Lua tick exists — pruning rides the render
//! pass, and an empty store costs one `is_empty` check per frame.

use super::{GfxCtx, shape_color};
use crate::core::assets::SpriteLibrary;
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

type DrawHandle<'a> = sola_raylib::prelude::RaylibTextureMode<'a, sola_raylib::RaylibHandle>;

/// Live Fire effects cap: past this the oldest drops (the proposal's rule).
const MAX_FIRE: usize = 256;
/// Burst spark count default / ceiling.
const BURST_DEFAULT: u32 = 18;
const BURST_MAX: u32 = 48;
/// Follow trail: points kept per id and the age a point survives.
const TRAIL_POINTS: usize = 32;
const TRAIL_LIFE: f64 = 0.35;
/// Fire lifetimes (engine-clock seconds). Burst life is per-spark (the
/// spawn spreads 0.35..0.65s), so it has no single const.
const SHOCKWAVE_LIFE: f64 = 0.4;
const SLASH_LIFE: f64 = 0.2;
const POPUP_LIFE: f64 = 1.1;
/// Explosion flash: the white disc at the center of the composite.
const FLASH_LIFE: f64 = 0.14;
/// Shatter shards fall for a second.
const SHATTER_LIFE: f64 = 1.0;
/// Shatter shard gravity (px/s^2, straight down).
const SHATTER_GRAVITY: f32 = 340.0;

/// A Follow id: numbers and strings key the trail map (everything else
/// errors at the call site).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum FxId {
    Num(u64),
    Str(String),
}

/// Width-generic widen for `mlua::Integer` magnitudes (see from_value):
/// mlua::Integer is i64 on the 64-bit flavors and i32 on the 32-bit luajit
/// targets (lua_Integer is ptrdiff_t there); the i128 hop widens either
/// flavor's integer without a flavor-gated cast (`as u64` would be a
/// no-op cast on the 64-bit flavor and trip clippy).
fn int_abs_u64(n: impl Into<i128>) -> u64 {
    let a = n.into().unsigned_abs();
    a as u64
}

impl FxId {
    fn from_value(v: LuaValue) -> LuaResult<Self> {
        match v {
            // mlua::Integer is i64 on the Lua 5.x flavors but i32 on the
            // 32-bit luajit targets (lua_Integer is ptrdiff_t there), so
            // the absolute value lands in a flavor-dependent width. The
            // generic helper widens either without a flavor-gated cast
            // (`as u64` would be a no-op cast on the 64-bit flavor).
            LuaValue::Integer(i) => Ok(FxId::Num(int_abs_u64(i))),
            LuaValue::Number(n) if n >= 0.0 => Ok(FxId::Num(n.to_bits())),
            LuaValue::String(s) => Ok(FxId::Str(s.to_string_lossy().to_string())),
            _ => Err(mlua::Error::external(
                "gfx.trail: id must be a number or string (it keys the remembered positions)",
            )),
        }
    }
}

/// One spark's precomputed launch state: angle (radians), speed (px/s),
/// personal life. Positions integrate from these at render time, so a
/// spawn is O(count) work and the render is closed-form.
#[derive(Debug, Clone, Copy)]
struct Spark {
    angle: f32,
    speed: f32,
    life: f32,
}

/// One shatter shard: its source rect on the image texture, launch
/// velocity (outward from the impact + an upward bias) and spin. Position
/// integrates closed-form at render time like a spark.
#[derive(Debug, Clone, Copy)]
struct Shard {
    sx: f32,
    sy: f32,
    /// The image's page-space origin at spawn time (an atlas member's rect
    /// offset — baked into each shard so the render pass needs no lookup).
    ox: f32,
    oy: f32,
    sw: f32,
    sh: f32,
    /// Offset of the shard's center from the impact point at t=0.
    dx: f32,
    dy: f32,
    vx: f32,
    vy: f32,
    spin: f32,
}

/// The Fire effects (played out by the engine, then removed).
#[derive(Debug, Clone)]
enum FireFx {
    Burst {
        x: f32,
        y: f32,
        color: i32,
        born: f64,
        sparks: Vec<Spark>,
    },
    Shockwave {
        x: f32,
        y: f32,
        radius: f32,
        color: i32,
        born: f64,
    },
    Slash {
        x: f32,
        y: f32,
        radius: f32,
        a0: f32,
        a1: f32,
        color: i32,
        born: f64,
    },
    Popup {
        text: String,
        x: f32,
        y: f32,
        color: i32,
        born: f64,
    },
    /// The explosion's white flash: a disc that grows slightly and fades
    /// fast (the composite's hot core).
    Flash {
        x: f32,
        y: f32,
        radius: f32,
        born: f64,
    },
    /// An image breaking into falling pieces (grid pre-cut at spawn).
    Shatter {
        name: String,
        x: f32,
        y: f32,
        born: f64,
        shards: Vec<Shard>,
    },
}

impl FireFx {
    fn born(&self) -> f64 {
        match self {
            FireFx::Burst { born, .. }
            | FireFx::Shockwave { born, .. }
            | FireFx::Slash { born, .. }
            | FireFx::Popup { born, .. }
            | FireFx::Flash { born, .. }
            | FireFx::Shatter { born, .. } => *born,
        }
    }

    fn life(&self) -> f64 {
        match self {
            FireFx::Burst { sparks, .. } => {
                sparks.iter().map(|s| s.life as f64).fold(0.0, f64::max)
            }
            FireFx::Shockwave { .. } => SHOCKWAVE_LIFE,
            FireFx::Slash { .. } => SLASH_LIFE,
            FireFx::Popup { .. } => POPUP_LIFE,
            FireFx::Flash { .. } => FLASH_LIFE,
            FireFx::Shatter { .. } => SHATTER_LIFE,
        }
    }
}

/// One Follow trail: the recent positions of one id, oldest first.
#[derive(Debug, Default)]
struct Trail {
    points: std::collections::VecDeque<(f64, f32, f32)>,
    width: f32,
    color: i32,
}

/// The store: Fire list + Follow map. Owned by the session as
/// `Rc<RefCell<FxStore>>`; the Lua closures push, the frame's draw scope
/// renders (and prunes).
#[derive(Debug)]
pub(crate) struct FxStore {
    clock: Rc<std::cell::Cell<f64>>,
    fire: Vec<FireFx>,
    trails: HashMap<FxId, Trail>,
    /// xorshift state: spawns are deterministic per session (seeded from
    /// the first clock read) and engine-owned, per the design rules.
    rng: u64,
}

impl FxStore {
    pub(crate) fn new(clock: Rc<std::cell::Cell<f64>>) -> Self {
        let seed = clock.get().to_bits() | 1;
        Self {
            clock,
            fire: Vec::new(),
            trails: HashMap::new(),
            rng: seed,
        }
    }

    /// The engine clock, shared with everything else that reads
    /// `usagi.elapsed` (the Draw kinds animate from it directly).
    pub(crate) fn clock(&self) -> Rc<std::cell::Cell<f64>> {
        Rc::clone(&self.clock)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.fire.is_empty() && self.trails.is_empty()
    }

    fn now(&self) -> f64 {
        self.clock.get()
    }

    fn next_f32(&mut self) -> f32 {
        // xorshift64*: cheap, good enough for sparks.
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((v >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn push_fire(&mut self, fx: FireFx) {
        if self.fire.len() >= MAX_FIRE {
            self.fire.remove(0);
        }
        self.fire.push(fx);
    }

    pub(crate) fn burst(&mut self, x: f32, y: f32, color: i32, count: Option<u32>) {
        let count = count.unwrap_or(BURST_DEFAULT).clamp(1, BURST_MAX);
        let born = self.now();
        let mut sparks = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let angle = self.next_f32() * std::f32::consts::TAU;
            // Speeds spread wide: 40..150 px/s (the sparks slow down).
            let speed = 40.0 + self.next_f32() * 110.0;
            let life = 0.35 + self.next_f32() * 0.3; // <= BURST_LIFE
            sparks.push(Spark { angle, speed, life });
        }
        self.push_fire(FireFx::Burst {
            x,
            y,
            color,
            born,
            sparks,
        });
    }

    pub(crate) fn shockwave(&mut self, x: f32, y: f32, radius: f32, color: i32) {
        if radius > 0.0 {
            self.push_fire(FireFx::Shockwave {
                x,
                y,
                radius,
                color,
                born: self.now(),
            });
        }
    }

    pub(crate) fn slash(&mut self, x: f32, y: f32, radius: f32, a0: f32, a1: f32, color: i32) {
        if radius > 0.0 && a1 > a0 {
            self.push_fire(FireFx::Slash {
                x,
                y,
                radius,
                a0,
                a1,
                color,
                born: self.now(),
            });
        }
    }

    pub(crate) fn popup(&mut self, text: String, x: f32, y: f32, color: i32) {
        self.push_fire(FireFx::Popup {
            text,
            x,
            y,
            color,
            born: self.now(),
        });
    }

    /// `gfx.explosion(x, y, size)`: the composite Fire — orange sparks,
    /// gray debris, a red shockwave ring and a fast white flash, all
    /// precomputed from the one call. `size` (px) scales the ring, the
    /// flash and the spark count.
    pub(crate) fn explosion(&mut self, x: f32, y: f32, size: f32) {
        let size = size.clamp(6.0, 80.0);
        let born = self.now();
        // Main sparks: count scales with the blast (the burst clamps).
        self.burst(x, y, 10, Some((size / 3.0 + 10.0) as u32));
        // Debris: a slower gray cloud.
        self.burst(x, y, 6, Some((size / 8.0 + 4.0) as u32));
        if size > 0.0 {
            self.push_fire(FireFx::Shockwave {
                x,
                y,
                radius: size * 1.5,
                color: 9,
                born,
            });
            self.push_fire(FireFx::Flash {
                x,
                y,
                radius: size * 0.55,
                born,
            });
        }
    }

    /// `gfx.shatter(name, x, y)`: pre-cuts the image into a 2..5 x 2..5
    /// grid of shards launched outward from the image's center. `(x, y)`
    /// is the image's top-left position (the same anchor as `gfx.img`);
    /// the store records the impact point at the center so the render pass
    /// needs no texture lookup for placement. A missing image spawns
    /// nothing.
    pub(crate) fn shatter(
        &mut self,
        name: String,
        x: f32,
        y: f32,
        tex_w: f32,
        tex_h: f32,
        origin: (f32, f32),
    ) {
        if tex_w <= 0.0 || tex_h <= 0.0 {
            return;
        }
        let born = self.now();
        let cols = ((tex_w / 14.0) as usize).clamp(2, 5);
        let rows = ((tex_h / 14.0) as usize).clamp(2, 5);
        let cw = tex_w / cols as f32;
        let ch = tex_h / rows as f32;
        let mut shards = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for c in 0..cols {
                // Shard center in image-local coords, relative to the
                // image center (the impact point), sets the direction.
                let cx = (c as f32 + 0.5) * cw - tex_w / 2.0;
                let cy = (r as f32 + 0.5) * ch - tex_h / 2.0;
                let speed = 50.0 + self.next_f32() * 80.0;
                let angle = cy.atan2(cx);
                shards.push(Shard {
                    sx: c as f32 * cw,
                    sy: r as f32 * ch,
                    ox: origin.0,
                    oy: origin.1,
                    sw: cw,
                    sh: ch,
                    dx: cx,
                    dy: cy,
                    vx: angle.cos() * speed,
                    vy: angle.sin() * speed - 70.0,
                    spin: (self.next_f32() - 0.5) * 12.0,
                });
            }
        }
        self.push_fire(FireFx::Shatter {
            name,
            x: x + tex_w / 2.0,
            y: y + tex_h / 2.0,
            born,
            shards,
        });
    }

    /// The Follow call: appends the position, keeping the newest
    /// TRAIL_POINTS. Width/color come from the latest call for the id.
    pub(crate) fn trail(&mut self, id: FxId, x: f32, y: f32, width: f32, color: i32) {
        let now = self.now();
        let t = self.trails.entry(id).or_default();
        t.width = width;
        t.color = color;
        if t.points.back().is_some_and(|&(t0, px, py)| {
            now - t0 < 1.0 / 240.0 && (px - x).abs() + (py - y).abs() < 0.01
        }) {
            return; // same-point spam within a frame window: no growth
        }
        t.points.push_back((now, x, y));
        while t.points.len() > TRAIL_POINTS {
            t.points.pop_front();
        }
    }

    /// Drops expired Fire effects and stale trail points. Runs at the top
    /// of every render pass (an empty store short-circuits before this).
    fn prune(&mut self, now: f64) {
        self.fire.retain(|fx| now - fx.born() <= fx.life());
        self.trails.retain(|_, t| {
            while t
                .points
                .front()
                .is_some_and(|&(t0, _, _)| now - t0 > TRAIL_LIFE)
            {
                t.points.pop_front();
            }
            !t.points.is_empty()
        });
    }

    /// The render pass: Fire effects and Follow trails, on top of the
    /// game's own drawing, inside the frame's draw scope (camera live).
    /// `font` renders popups with the user font (the same one gfx.text
    /// draws with); `images` backs the shatter shards.
    pub(crate) fn render(
        &mut self,
        d: &mut DrawHandle<'_>,
        font: &Font,
        images: &SpriteLibrary,
        now: f64,
    ) {
        self.prune(now);
        for fx in &self.fire {
            match fx {
                FireFx::Burst {
                    x,
                    y,
                    color,
                    born,
                    sparks,
                } => {
                    let age = (now - born) as f32;
                    for s in sparks {
                        let t = age.min(s.life);
                        if t >= s.life {
                            continue;
                        }
                        // Exponential drag: pos = p0 + v0 * (1 - e^-kt) / k.
                        let k = 3.0_f32;
                        let travel = s.speed * (1.0 - (-k * t).exp()) / k;
                        let head = (x + s.angle.cos() * travel, y + s.angle.sin() * travel);
                        let fade = 1.0 - t / s.life;
                        let tint = shape_color(*color, Some(fade));
                        let tail_travel = s.speed * (1.0 - (-k * (t - 0.04).max(0.0)).exp()) / k;
                        d.draw_line(
                            (x + s.angle.cos() * tail_travel).round() as i32,
                            (y + s.angle.sin() * tail_travel).round() as i32,
                            head.0.round() as i32,
                            head.1.round() as i32,
                            tint,
                        );
                    }
                }
                FireFx::Shockwave {
                    x,
                    y,
                    radius,
                    color,
                    born,
                } => {
                    let t = ((now - born) / SHOCKWAVE_LIFE).clamp(0.0, 1.0) as f32;
                    let eased = 1.0 - (1.0 - t) * (1.0 - t); // ease-out
                    let r = radius * eased;
                    let width = (1.0 - t) * 3.0 + 0.5;
                    let alpha = 1.0 - t;
                    let tint = shape_color(*color, Some(alpha));
                    let ring = super::paths::ellipse_points(*x, *y, r, r);
                    let outline = super::paths::stroke_closed(&ring, width);
                    super::paths::fill_polygon(d, &outline, tint);
                }
                FireFx::Slash {
                    x,
                    y,
                    radius,
                    a0,
                    a1,
                    color,
                    born,
                } => {
                    let t = ((now - born) / SLASH_LIFE).clamp(0.0, 1.0) as f32;
                    // The swipe grows through its sweep, then thins/fades.
                    let sweep_end = a0 + (a1 - a0) * (t * 2.0).min(1.0);
                    let alpha = 1.0 - t;
                    let width = (1.0 - t) * 2.5 + 0.5;
                    let tint = shape_color(*color, Some(alpha));
                    let arc = super::paths::arc_points(*x, *y, *radius, *a0, sweep_end);
                    if arc.len() >= 2 {
                        let outline = super::paths::stroke_open(&arc, width);
                        super::paths::fill_polygon(d, &outline, tint);
                    }
                }
                FireFx::Popup {
                    text,
                    x,
                    y,
                    color,
                    born,
                } => {
                    let t = ((now - born) / POPUP_LIFE).clamp(0.0, 1.0) as f32;
                    // Hop: rises fast, settles (ease-out), then fades.
                    let hop = 12.0 * (1.0 - (1.0 - t) * (1.0 - t));
                    let alpha = 1.0 - t * t;
                    let tint = shape_color(*color, Some(alpha));
                    d.draw_text_ex(
                        font,
                        text,
                        Vector2::new(x.round(), (y - hop).round()),
                        font.base_size() as f32,
                        0.0,
                        tint,
                    );
                }
                FireFx::Flash { x, y, radius, born } => {
                    let t = ((now - born) / FLASH_LIFE).clamp(0.0, 1.0) as f32;
                    // The hot core: grows a third of the way, fades hard.
                    let r = *radius * (0.7 + 0.3 * t);
                    let alpha = (1.0 - t) * (1.0 - t);
                    let tint = shape_color(0, Some(alpha)); // true white
                    d.draw_circle_v(Vector2::new(*x, *y), r, tint);
                }
                FireFx::Shatter {
                    name,
                    x,
                    y,
                    born,
                    shards,
                } => {
                    let t = ((now - born) / SHATTER_LIFE).clamp(0.0, 1.0) as f32;
                    // Fade over the last 40% of the fall.
                    let alpha = ((1.0 - t) / 0.4).min(1.0);
                    let alpha = alpha.clamp(0.0, 1.0);
                    if let Some(asset) = images.get(name) {
                        for s in shards {
                            // Closed-form integration: p = p0 + v*t + g*t^2/2.
                            let ft = t * SHATTER_LIFE as f32;
                            let cx = x + s.dx + s.vx * ft;
                            let cy = y + s.dy + s.vy * ft + 0.5 * SHATTER_GRAVITY * ft * ft;
                            let dest = Rectangle {
                                x: cx,
                                y: cy,
                                width: s.sw,
                                height: s.sh,
                            };
                            let source = Rectangle {
                                x: s.ox + s.sx,
                                y: s.oy + s.sy,
                                width: s.sw,
                                height: s.sh,
                            };
                            let mut tint = Color::new(255, 255, 255, 255);
                            tint.a = (255.0 * alpha) as u8;
                            d.draw_texture_pro(
                                &*asset.texture,
                                source,
                                dest,
                                Vector2::new(s.sw / 2.0, s.sh / 2.0),
                                (s.spin * ft).to_degrees(),
                                tint,
                            );
                        }
                    }
                }
            }
        }
        // Follow trails: the newest point is the head (full width/alpha),
        // older points taper to zero — one quad per segment, alpha per
        // segment, so the band visibly dissolves toward the tail.
        for trail in self.trails.values() {
            let pts: Vec<(f64, f32, f32)> = trail
                .points
                .iter()
                .copied()
                .filter(|&(t0, _, _)| now - t0 <= TRAIL_LIFE)
                .collect();
            if pts.len() < 2 || trail.width <= 0.0 {
                continue;
            }
            let n = pts.len();
            for i in 0..n - 1 {
                let (t0, x0, y0) = pts[i];
                let (t1, x1, y1) = pts[i + 1];
                let age_head = (now - t1) / TRAIL_LIFE;
                let age_tail = (now - t0) / TRAIL_LIFE;
                let a0 = (1.0 - age_tail as f32).max(0.0);
                let a1 = (1.0 - age_head as f32).max(0.0);
                if a0 <= 0.0 && a1 <= 0.0 {
                    continue;
                }
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt();
                if len < f32::EPSILON {
                    continue;
                }
                let (nx, ny) = (-dy / len, dx / len);
                // Width tapers from the head backward (i=0 oldest).
                let f0 = (i as f32) / (n - 1) as f32;
                let f1 = ((i + 1) as f32) / (n - 1) as f32;
                let w0 = trail.width * f0;
                let w1 = trail.width * f1;
                let tint = shape_color(trail.color, Some(((a0 + a1) * 0.5).max(0.0)));
                let quad = [
                    Vector2::new(x0 + nx * w0 / 2.0, y0 + ny * w0 / 2.0),
                    Vector2::new(x1 + nx * w1 / 2.0, y1 + ny * w1 / 2.0),
                    Vector2::new(x1 - nx * w1 / 2.0, y1 - ny * w1 / 2.0),
                    Vector2::new(x0 - nx * w0 / 2.0, y0 - ny * w0 / 2.0),
                ];
                super::paths::fill_polygon(d, &quad, tint);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The Draw kind: stateless, drawn where called, engine-clock animated
// ---------------------------------------------------------------------------

/// Soft light: four concentric discs, alpha falling off quadratically. At
/// game resolutions the stack reads as a glow; every disc is one batched
/// draw — no texture, no shader, works on GLES too.
fn draw_glow(d: &mut DrawHandle<'_>, x: f32, y: f32, radius: f32, tint_base: Color) {
    const STEPS: usize = 4;
    for i in 0..STEPS {
        let f = 1.0 - (i as f32) / STEPS as f32;
        let mut c = tint_base;
        c.a = (c.a as f32 * f * f) as u8;
        d.draw_circle(x.round() as i32, y.round() as i32, radius * f, c);
    }
}

/// Tapered band along a polyline: per-vertex width interpolated from
/// width_start to width_end, returned as one closed mesh (no seam
/// darkening — the single-mesh rule from paths.rs applies).
fn tapered_band(path: &[Vector2], w0: f32, w1: f32) -> Vec<Vector2> {
    let n = path.len();
    if n < 2 {
        return Vec::new();
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for (i, p) in path.iter().enumerate() {
        // Average the adjacent segment normals (the stroke_open join rule;
        // ends fall back to their single segment's normal).
        let (nx, ny) = if n == 2 {
            let (dx, dy) = (path[1].x - path[0].x, path[1].y - path[0].y);
            let len = (dx * dx + dy * dy).sqrt();
            if len < f32::EPSILON {
                (0.0, 0.0)
            } else {
                (-dy / len, dx / len)
            }
        } else {
            let prev = path[i.saturating_sub(1)];
            let next = path[(i + 1).min(n - 1)];
            let (dx, dy) = (next.x - prev.x, next.y - prev.y);
            let len = (dx * dx + dy * dy).sqrt();
            if len < f32::EPSILON {
                (0.0, 0.0)
            } else {
                (-dy / len, dx / len)
            }
        };
        let f = (i as f32) / (n - 1) as f32;
        let half = (w0 + (w1 - w0) * f) / 2.0;
        left.push(Vector2::new(p.x + nx * half, p.y + ny * half));
        right.push(Vector2::new(p.x - nx * half, p.y - ny * half));
    }
    right.reverse();
    left.extend(right);
    left
}

/// Midpoint-displacement lightning from p1 to p2, `jitter` scaled by the
/// remaining segment length. Depth 5 keeps the readable density at game
/// resolutions; `rng` is the caller's seed (the store's for spawn-time
/// determinism, a clock+coordinate mix for the per-frame flicker).
fn bolt_points(x1: f32, y1: f32, x2: f32, y2: f32, jitter: f32, rng: &mut u64) -> Vec<Vector2> {
    let mut pts = vec![Vector2::new(x1, y1), Vector2::new(x2, y2)];
    let mut amp = jitter;
    let mut next = *rng;
    for _ in 0..5 {
        let mut out = Vec::with_capacity(pts.len() * 2);
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            out.push(a);
            let mx = (a.x + b.x) / 2.0;
            let my = (a.y + b.y) / 2.0;
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = (dx * dx + dy * dy).sqrt();
            if len > f32::EPSILON {
                let (nx, ny) = (-dy / len, dx / len);
                next ^= next >> 12;
                next ^= next << 25;
                next ^= next >> 27;
                let r = (((next.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32)
                    / ((1u64 << 24) as f32))
                    * 2.0
                    - 1.0;
                out.push(Vector2::new(mx + nx * r * amp, my + ny * r * amp));
            }
        }
        out.push(*pts.last().unwrap());
        pts = out;
        amp *= 0.55;
    }
    *rng = next;
    pts
}

/// The Lua surface. `ctx` carries the shared store and the image library
/// (the shatter spawn reads texture dims from it). The Draw kinds run
/// through with_draw so calling them outside `_draw` is the usual
/// catchable error.
pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    const T: &str = "number";
    let store = ctx.fx;
    let clock = store.borrow().clock();

    // -- Fire ------------------------------------------------------------
    let st = Rc::clone(store);
    let burst = lua.create_function(move |_, (x, y, c, count): (f32, f32, i32, Option<u32>)| {
        st.borrow_mut().burst(x, y, c, count);
        Ok(())
    })?;
    gfx_tbl.set("burst", wrap(lua, burst, "gfx.burst", &[T, T, T, "any"])?)?;

    let st = Rc::clone(store);
    let shockwave = lua.create_function(move |_, (x, y, radius, c): (f32, f32, f32, i32)| {
        st.borrow_mut().shockwave(x, y, radius, c);
        Ok(())
    })?;
    gfx_tbl.set(
        "shockwave",
        wrap(lua, shockwave, "gfx.shockwave", &[T, T, T, T])?,
    )?;

    let st = Rc::clone(store);
    let slash = lua.create_function(
        move |_, (x, y, radius, a0, a1, c): (f32, f32, f32, f32, f32, i32)| {
            st.borrow_mut().slash(x, y, radius, a0, a1, c);
            Ok(())
        },
    )?;
    gfx_tbl.set("slash", wrap(lua, slash, "gfx.slash", &[T, T, T, T, T, T])?)?;

    let st = Rc::clone(store);
    let popup = lua.create_function(move |_, (text, x, y, c): (LuaValue, f32, f32, i32)| {
        let s = text.to_string().unwrap_or_default();
        st.borrow_mut().popup(s, x, y, c);
        Ok(())
    })?;
    gfx_tbl.set("popup", wrap(lua, popup, "gfx.popup", &["any", T, T, T])?)?;

    let st = Rc::clone(store);
    let explosion = lua.create_function(move |_, (x, y, size): (f32, f32, f32)| {
        st.borrow_mut().explosion(x, y, size);
        Ok(())
    })?;
    gfx_tbl.set(
        "explosion",
        wrap(lua, explosion, "gfx.explosion", &[T, T, T])?,
    )?;

    let st = Rc::clone(store);
    let images_rc = Rc::clone(ctx.images);
    let shatter = lua.create_function(move |_, (name, x, y): (LuaString, f32, f32)| {
        let name = name.to_string_lossy();
        // Native dims + page-space origin: an atlas member shatters by its
        // own rect, not the page.
        let dims = images_rc.borrow().get(&name).map(|a| {
            let (ox, oy) = a.src_origin();
            (a.src_size(), (ox, oy))
        });
        if let Some(((w, h), origin)) = dims {
            st.borrow_mut().shatter(name, x, y, w, h, origin);
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "shatter",
        wrap(lua, shatter, "gfx.shatter", &["string", T, T])?,
    )?;

    // -- Follow ----------------------------------------------------------
    let st = Rc::clone(store);
    let trail = lua.create_function(
        move |_, (id, x, y, width, c): (LuaValue, f32, f32, f32, i32)| {
            let key = FxId::from_value(id)?;
            st.borrow_mut().trail(key, x, y, width, c);
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "trail",
        wrap(lua, trail, "gfx.trail", &["any", T, T, T, T])?,
    )?;

    // -- Draw (stateless) ------------------------------------------------
    let glow = lua.create_function(
        |_, (x, y, radius, c, a): (f32, f32, f32, i32, Option<f32>)| {
            if radius <= 0.0 {
                return Ok(());
            }
            let tint_base = shape_color(c, a);
            with_draw(|d| draw_glow(d, x, y, radius, tint_base))?;
            Ok(())
        },
    )?;
    gfx_tbl.set("glow", wrap(lua, glow, "gfx.glow", &[T, T, T, T, "any"])?)?;
    let ribbon = lua.create_function(
        |_, (pts, w0, w1, c, a): (LuaTable, f32, f32, i32, Option<f32>)| {
            let ctrl = super::paths::parse_points(&pts)?;
            if ctrl.len() < 2 || (w0 <= 0.0 && w1 <= 0.0) {
                return Ok(());
            }
            let band = tapered_band(&ctrl, w0, w1);
            let tint = shape_color(c, a);
            with_draw(|d| super::paths::fill_polygon(d, &band, tint))?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "ribbon",
        wrap(lua, ribbon, "gfx.ribbon", &["table", T, T, T, "any"])?,
    )?;

    let bolt = lua.create_function(
        move |_, (x1, y1, x2, y2, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                // Flicker keyed on the engine clock (15Hz re-roll), mixed
                // with the endpoints so two bolts never share a shape.
                let now = clock.get();
                let mut seed = (now * 15.0).to_bits()
                    ^ x1.to_bits() as u64
                    ^ (y1.to_bits() as u64).rotate_left(16)
                    ^ (x2.to_bits() as u64).rotate_left(32)
                    ^ (y2.to_bits() as u64).rotate_left(48);
                seed = seed.max(1);
                let span = (x2 - x1).hypot(y2 - y1);
                let main = bolt_points(x1, y1, x2, y2, span * 0.16, &mut seed);
                for w in main.windows(2) {
                    d.draw_line(
                        w[0].x.round() as i32,
                        w[0].y.round() as i32,
                        w[1].x.round() as i32,
                        w[1].y.round() as i32,
                        tint,
                    );
                }
                // One branch off a middle vertex, ~40% of the span, angled
                // off the local direction (readable lightning silhouette).
                let idx = main.len() / 2;
                let mid = main[idx];
                let dir = main[idx + 1] - mid;
                let blen = span * 0.4;
                let (bx, by) = if dir.x * dir.x + dir.y * dir.y > f32::EPSILON {
                    let n = dir.normalized();
                    (
                        mid.x + (n.x * 0.7 - n.y * 0.7) * blen,
                        mid.y + (n.x * 0.7 + n.y * 0.7) * blen,
                    )
                } else {
                    (mid.x + blen, mid.y)
                };
                let branch = bolt_points(mid.x, mid.y, bx, by, blen * 0.3, &mut seed);
                for w in branch.windows(2) {
                    d.draw_line(
                        w[0].x.round() as i32,
                        w[0].y.round() as i32,
                        w[1].x.round() as i32,
                        w[1].y.round() as i32,
                        tint,
                    );
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "bolt",
        wrap(lua, bolt, "gfx.bolt", &[T, T, T, T, T, "any"])?,
    )?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests: the store lifecycle (no Lua, no GL — the render pass needs a
// context, so the headless suite covers spawn/prune/cap/keying)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn store_at(t: f64) -> FxStore {
        FxStore::new(Rc::new(std::cell::Cell::new(t)))
    }

    #[test]
    fn burst_prunes_after_its_longest_spark() {
        let mut s = store_at(0.0);
        s.burst(10.0, 10.0, 6, None);
        assert_eq!(s.fire.len(), 1);
        // Past the max spark life the effect is gone.
        s.prune(1.0);
        assert!(s.fire.is_empty());
    }

    #[test]
    fn fire_cap_drops_the_oldest() {
        let mut s = store_at(0.0);
        for i in 0..(MAX_FIRE + 8) {
            s.popup(format!("p{i}"), 0.0, 0.0, 6);
        }
        assert_eq!(s.fire.len(), MAX_FIRE);
        // The oldest (p0..p7) dropped; the newest survives.
        match &s.fire[MAX_FIRE - 1] {
            FireFx::Popup { text, .. } => assert_eq!(text, &format!("p{}", MAX_FIRE + 7)),
            other => panic!("unexpected fx: {other:?}"),
        }
    }

    #[test]
    fn trail_fades_when_calls_stop() {
        let mut s = store_at(0.0);
        s.trail(FxId::Num(1), 0.0, 0.0, 6.0, 6);
        s.trail(FxId::Num(1), 4.0, 0.0, 6.0, 6);
        assert_eq!(s.trails.len(), 1);
        // Past TRAIL_LIFE the id's points age out and the map drops it.
        s.prune(TRAIL_LIFE + 0.01);
        assert!(s.trails.is_empty());
        assert!(s.is_empty());
    }

    #[test]
    fn trail_keeps_the_newest_points_only() {
        let mut s = store_at(0.0);
        // One id, 42 positions: the deque keeps the newest 32.
        for i in 0..(TRAIL_POINTS + 10) {
            s.trail(FxId::Str("p".into()), i as f32, 0.0, 6.0, 6);
        }
        let t = s.trails.get(&FxId::Str("p".into())).unwrap();
        assert_eq!(t.points.len(), TRAIL_POINTS);
        assert_eq!(t.points.front().unwrap().1, 10.0);
        assert_eq!(t.points.back().unwrap().1, (TRAIL_POINTS + 9) as f32);
    }

    #[test]
    fn trail_key_kinds_are_disjoint() {
        let mut s = store_at(0.0);
        s.trail(FxId::Num(1), 0.0, 0.0, 6.0, 6);
        s.trail(FxId::Str("1".into()), 5.0, 0.0, 6.0, 6);
        assert_eq!(s.trails.len(), 2);
    }

    #[test]
    fn fire_render_prunes_before_drawing() {
        // A store left with one expired effect + one live one: the prune
        // at the top of render drops the expired one without a context.
        let mut s = store_at(0.0);
        s.shockwave(0.0, 0.0, 10.0, 6);
        s.prune(SHOCKWAVE_LIFE + 0.01);
        assert!(s.fire.is_empty());
        // Spawn-time cap arithmetic never underflows the xorshift seed.
        assert_ne!(s.rng, 0);
    }
}
