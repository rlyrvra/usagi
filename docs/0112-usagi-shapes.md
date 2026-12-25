# usagi_shapes — the shapes & effects proposal, as the fork builds it

Status: **wave 1 landed** (the easy part — pure geometry + the core effect
kinds). This document is the standing plan for everything after it, and the
home of the fork's shape philosophy.

## The fork's philosophy (why this surface exists)

LÖVE hands you basic geometry — `rectangle`, `circle`, `polygon` — and you
build the star yourself: the math for a tapered comet, a flickering bolt or
a dithered glow is *your* weekend. Usagi's fork starts from the opposite
end: **the star already has a name.** `gfx.taper_fill`, `gfx.bolt`,
`gfx.glow` — you call the thing you mean, and the engine does the rest.

The friction this removes is specifically **mathematical**: shapes that are
easy to *picture* but hard to *derive* — the offset ring of a mitered
stroke, the ear clip of a concave star, the winding that keeps raylib's
backface culling from eating your fill, the Catmull-Rom tangent math, the
midpoint-displacement jitter of lightning. The fork's way is to **tame that
math inside one function** with good defaults, so a game reads as intent:

```lua
-- the LÖVE way: derive the outline, mind the winding, blend the seams
-- the usagi way:
gfx.taper_fill(head_x, head_y, tail_x, tail_y, 7, 1, gfx.COLOR_YELLOW)
```

Design rules (unchanged from the proposal):

1. **One call, one complete result.** No function needs a second one to be
   useful.
2. **No setup or cleanup.** The engine owns time, randomness, memory and
   lifetimes — there is no seed to manage, no emitter to free, no batch to
   flush.
3. **Short signatures.** Position, size and color come first. Optional
   values go last and have good defaults (alpha is the uniform trailing
   optional across the whole gfx surface).
4. **Works everywhere.** Each function draws on desktop, web and Android
   through the same batched path — no GPU compute required (a compute
   variant may arrive later, opt-in, never forced).
5. **Stays on palette.** Shading, gradients and fades use palette colors
   through `shape_color`, with dithering where needed.

## How calls behave

| Kind | How you use it | What the engine does |
| --- | --- | --- |
| **Draw** | Call every frame | Draws it now, animating from the engine clock |
| **Fire** | Call once | Plays the effect to the end, then removes it |
| **Follow** | Call every frame with an `id` | Remembers recent positions and fades out when calls stop |

Fire and Follow effects use world coordinates and render on top of the
game's own drawing (inside the frame's draw scope, camera live, before the
flash/transition overlays). When too many Fire effects are alive, the
oldest is dropped (cap 256). There is no Lua tick: pruning rides the render
pass, and an empty store costs one `is_empty` check per frame.

## Wave 1 — landed (patch series 3.0.0)

All of these are single-mesh draws: one fan / ear clip / stroke ring per
shape, so alpha < 1 never blends a shape over itself (no darker joints or
seams). Angles are radians, 0 = +x, positive sweeps clockwise on screen
(the module-wide convention).

### The new fills (`src/core/api/gfx/paths.rs`)

| Function | Kind | What you see |
| --- | --- | --- |
| `gfx.rect_rot_fill(x, y, w, h, rotation, color, alpha?)` | Draw | A rect spun about its center (debris, tilted bars); (x, y) stays the unrotated top-left |
| `gfx.elli_rot_fill(x, y, rx, ry, rotation, color, alpha?)` | Draw | An ellipse spun about its center |
| `gfx.taper_fill(x1, y1, x2, y2, r1, r2, color, alpha?)` | Draw | The tapered band between two caps — limbs, tails, comets; a zero-length segment draws the circle of max(r1, r2) |
| `gfx.star_fill(x, y, r_outer, r_inner, tips, rotation, color, alpha?)` | Draw | Pickups, impacts (tips clamps to >= 2; concave fills ride the ear clip) |
| `gfx.chord_fill(x, y, r, a0, a1, color, alpha?)` | Draw | Domes, liquid levels (`a1 <= a0` draws nothing; a full-turn sweep degrades to the disc) |
| `gfx.arrow(x1, y1, x2, y2, head_size, color, alpha?)` | Draw | Vectors, pointers |
| `gfx.spline_ex(points, thickness, color, alpha?)` | Draw | Ropes, paths — Catmull-Rom through the control points, stroked |
| `gfx.spline_fill(points, color, alpha?)` | Draw | Smooth closed blobs — the same curve, closed and filled as one mesh |

### The core effects (`src/core/api/gfx/fx.rs`) — the model proof

The proposal's build order step 1, minus the composite explosion:

| Function | Kind | What you see |
| --- | --- | --- |
| `gfx.glow(x, y, radius, color, alpha?)` | Draw | A soft light: four stacked discs, alpha falling off quadratically |
| `gfx.ribbon(points, width_start, width_end, color, alpha?)` | Draw | A tapering band for tentacles, slashes and streamers |
| `gfx.bolt(x1, y1, x2, y2, color, alpha?)` | Draw | Flickering, branching lightning; the shape re-rolls at 15Hz from the engine clock |
| `gfx.burst(x, y, color, count?)` | Fire | Sparks that fly out, slow down and fade (default 18, clamp 1..48) |
| `gfx.shockwave(x, y, radius, color)` | Fire | An expanding ring that thins out (0.4s) |
| `gfx.slash(x, y, radius, a0, a1, color)` | Fire | A sword swipe that grows through its sweep, then fades (0.2s) |
| `gfx.popup(text, x, y, color)` | Fire | A damage number or label that hops and fades (1.1s), user font |
| `gfx.trail(id, x, y, width, color)` | Follow | A fading tail behind anything that moves (newest 32 points, 0.35s window) |

Demo: `examples/usagi_shapes/` (smoke: `USAGI_SHAPES_SMOKE=1`).

## Wave 2 — the remaining 2D effects (planned)

| Function | Kind | What you see |
| --- | --- | --- |
| `gfx.explosion(x, y, size)` | Fire | Flash, fireball, debris and smoke (composite: burst + shockwave + popup-style flash with the same store) |
| `gfx.poly_grad(points, color_a, color_b, angle, alpha?)` | Draw | A dithered gradient inside any polygon (4-stop design in 0110) |
| `gfx.img_quad(name, x1..x4, alpha?)` | Draw | An image bent to four corners: card flips, floors, walls |
| `gfx.img_outline(name, x, y, color)` | Draw | An image with a clean outline |
| `gfx.dissolve(name, x, y, progress)` | Draw | An image breaking down into pixels |
| `gfx.shatter(name, x, y)` | Fire | An image breaking into falling pieces |
| `gfx.beam(x1, y1, x2, y2, width, color)` | Draw | A pulsing laser with a bright core |
| `gfx.fire(x, y, w, h)` | Draw | Living flames |
| `gfx.smoke(x, y, size)` | Draw | A rising plume |
| `gfx.water(x, y, w, h, color)` | Draw | A rippling surface with reflections |
| `gfx.aura(x, y, radius, color)` | Draw | Orbiting energy for power-ups |
| `gfx.rain(amount)` / `gfx.snow(amount)` | Draw | Full-screen weather |
| `gfx.starfield(speed)` | Draw | A layered, scrolling star background |

## Wave 3 — faux 3D (planned)

Solid-looking objects with no camera; the engine picks the face shades from
one color (the palette's light/dark steps):

| Function | What you see |
| --- | --- |
| `gfx.iso_box(x, y, w, d, h, color)` | An isometric block |
| `gfx.iso_pyramid(x, y, w, d, h, color)` | An isometric pyramid |
| `gfx.cylinder(x, y, rx, ry, h, color)` | A can or pillar |
| `gfx.cone(x, y, rx, ry, h, color)` | A cone |

## Wave 4 — true 3D (`g3d`, planned)

A default camera means the first call shows something. The engine handles
depth and flat shading. `g3d.camera(px, py, pz, tx, ty, tz, fov?)` exists
only for a different view. Solids accept optional `yaw`/`pitch` at the end.
Raylib already ships the 3D primitives (cube, sphere, cylinder, plane), so
the native versions are mostly binding work against `sola-raylib` — the
fork adds the shading-from-one-color rule and the builder calls.

| Function | What you see |
| --- | --- |
| `g3d.line / tri_fill / cube / box / sphere` | The base solids |
| `g3d.cylinder / cone / pyramid / capsule / torus` | The round solids |
| `g3d.plane / grid / floor(name, scroll_x, scroll_y)` | Ground surfaces |
| `g3d.extrude(points, x, y, z, depth, color)` | A 2D outline made solid |
| `g3d.lathe(profile, x, y, z, color)` | A profile spun into a vase or tower |
| `g3d.tube(points3d, r, color)` | Pipes, worms, tracks |
| `g3d.terrain(heights, columns, spacing, color)` | Hills and valleys |
| `g3d.planet(name, x, y, z, r)` | A spinning, textured globe |
| `g3d.billboard(name, x, y, z, scale?)` | A sprite that always faces the camera |

Platform gates for wave 4: depth test on GLES 2.0 (Android) works with the
stock pipeline; web checks land with the wave (the proposal's step 3
requires it).

## Build order (from the proposal, annotated)

1. **Prove the model:** burst, trail, glow, ribbon (+ bolt, shockwave,
   slash, popup). **Done in wave 1** — all three call kinds covered by the
   one store.
2. **Finish the 2D set:** wave 2 above, then the shape batch variants that
   follow the existing naming (`*_rot_fills`, `tapers_fill`, ...).
3. **Start 3D:** line, tri_fill, cube, sphere — depth + shading tested on
   web and Android.
4. **Expand 3D:** the remaining solids and builders.

## Engineering notes (the parts that bit)

- **Winding:** raylib culls back faces (front = GL_CCW in clip space, post
  Y-flip ortho). Every fill goes through `fill_polygon`, which normalizes
  the winding (fan fast path for convex, ear clip for concave), so callers
  can pass points in any order.
- **One mesh per shape:** fills and strokes resolve to a single closed
  polygon; alpha < 1 never self-blends.
- **`sin_cos` order:** Rust's `f32::sin_cos` returns `(sin, cos)` — the
  taper cap generation flipped its caps until the headless geometry test
  caught it. Geometry core tests live next to the code (paths.rs).
- **Fire/Follow render seam:** the frame's draw scope renders the store
  after the game's `_draw` returns, with the camera still live (world
  coordinates) and before the flash/transition overlays. Rust-only — no
  Lua closure runs there.
- **Engine-owned randomness:** a store-local xorshift (seeded from the
  engine clock) precomputes spawn states; bolt re-rolls per frame from a
  clock+coordinate mix. No Lua-visible RNG, no seeds to manage.
