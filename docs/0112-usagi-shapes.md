# usagi_shapes — the shapes & effects proposal, as the fork builds it

Status: **waves 1-4 landed** (the fills, the effect core, the remaining 2D
set, the faux 3D solids, and the true 3D surface). This document stays the
home of the fork's shape philosophy and the record of what the later waves
decided.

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
midpoint-displacement jitter of lightning, the parallel-transport frames
that keep a swept tube from flipping. The fork's way is to **tame that math
inside one function** with good defaults, so a game reads as intent:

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

Draw-kind calls raise the usual catchable `gfx.* called outside _draw`
error when made from `_update` — the demo arms its bolt in `_update` and
renders it in `_draw` (see `examples/usagi_shapes`), which is the pattern
to copy: state in `_update`, pixels in `_draw`.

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

## Wave 2 — the remaining 2D effects (landed)

### The composite + the image fx (`fx.rs`, `draw.rs`)

| Function | Kind | What you see |
| --- | --- | --- |
| `gfx.explosion(x, y, size)` | Fire | The composite: orange sparks + gray debris bursts, a red shockwave ring, and a fast white flash (0.14s) — four precomputed pushes from one call; `size` (6..80) scales everything |
| `gfx.shatter(name, x, y)` | Fire | The image (same top-left anchor as `gfx.img`) pre-cut into a 2..5 x 2..5 grid of shards that launch outward from its center, spin, fall under gravity and fade over 1s |
| `gfx.img_quad(name, x1, y1 .. x4, y4, alpha?)` | Draw | The image bent to four corners through one rlgl textured quad (card flips, floors, walls); corner order maps to UV (0,0), (1,0), (1,1), (0,1), winding-normalized like every fill |
| `gfx.img_outline(name, x, y, color, alpha?)` | Draw | A 1px silhouette hugging the image: edge pixels (an opaque pixel with a transparent 8-neighbor) stamp their color into the empty neighbors, then the image draws on top — palette-exact, no cached copies |
| `gfx.dissolve(name, x, y, progress)` | Draw | The image breaking into pixels: every pixel whose deterministic hash fell below `progress` disappears; 0 = the plain image, 1 = gone, reload-stable (no RNG) |

### The procedural + the ambients (`ambient.rs`, `paths.rs`)

| Function | Kind | What you see |
| --- | --- | --- |
| `gfx.poly_grad(points, color_a, color_b, angle, alpha?)` | Draw | A gradient fill inside any polygon: Sutherland-Hodgman half-plane clips slice it into 24 bands along the gradient axis, one mesh per band, the color lerped between the two slots at each band's center — smooth at game resolution, exact shared edges (no seams), alpha-safe |
| `gfx.beam(x1, y1, x2, y2, width, color, alpha?)` | Draw | A pulsing laser: a wide soft body under a bright hot core, both pulsing from the clock |
| `gfx.aura(x, y, radius, color, alpha?)` | Draw | Orbiting energy: a faint core and ring plus six orbs circling on clock-driven phases |
| `gfx.fire(x, y, w, h, alpha?)` | Draw | Living flames: three layered blob bands (red base, orange body, yellow core) cycling bottom-up, deterministic phases, no RNG |
| `gfx.smoke(x, y, size, alpha?)` | Draw | A rising plume: seven puffs that grow and fade on the clock |
| `gfx.water(x, y, w, h, color, alpha?)` | Draw | A rippling surface: a sine surface over a translucent body plus four drifting glints |
| `gfx.rain(amount)` | Draw | Full-screen slanted streaks wrapping the game resolution (clamp 1..220) |
| `gfx.snow(amount)` | Draw | Full-screen flakes with a per-flake sine sway (clamp 1..160) |
| `gfx.starfield(speed)` | Draw | A layered, scrolling star background: three parallax layers, brighter and sparser in front |

The ambients' design rule, kept from the proposal: **deterministic,
engine-owned motion.** There is no RNG anywhere in wave 2 — every animation
is a pure function of the engine clock plus per-element constant phases
(the weather places its elements from an integer hash), so two sessions at
the same elapsed time render the same frame and a live reload cannot jump.

## Wave 3 — faux 3D (landed, `gfx/faux3.rs`)

Solid-looking screen-space objects with no camera; the engine picks the
face shades from the ONE color (the shading-from-one-color rule): tops
lighten toward white, sides darken toward black, all from the same palette
slot. Faces ride the same single-mesh fill path as the 2D fills.

| Function | What you see |
| --- | --- |
| `gfx.iso_box(x, y, w, d, h, color, alpha?)` | An isometric block; `(x, y)` is the footprint's front corner, `w`/`d` span the two iso axes, `h` rises straight up |
| `gfx.iso_pyramid(x, y, w, d, h, color, alpha?)` | An isometric pyramid (apex over the footprint's center; the two back faces paint dark before the two front faces) |
| `gfx.cylinder(x, y, rx, ry, h, color, alpha?)` | A can or pillar; `(x, y)` is the base ellipse's center, the body rises `h` |
| `gfx.cone(x, y, rx, ry, h, color, alpha?)` | A cone with the apex `h` straight above the base ellipse's center |

## Wave 4 — true 3D (`g3d`, landed, `gfx/g3d.rs`)

True 3D drawn INTO the game's render target, so it composes with the 2D
world exactly like any other draw. **A default camera means the first call
shows something** — `g3d.cube(0, 0, 0, 1, gfx.COLOR_RED)` renders
immediately; `g3d.camera(px, py, pz, tx, ty, tz, fov?)` exists only to
change the view (it persists across frames, like the 2D camera). The
default view is (0, 6, 9) looking at the origin, fovy 45.

Every g3d call opens mode-3D against the session camera, draws, and closes;
raylib flushes the 2D batch at both boundaries, so 2D and 3D draws
interleave freely inside `_draw`. The game RT carries a depth renderbuffer
(raylib's LoadRenderTexture allocates one), so depth testing works on
desktop GL, web GLES and Android GLES alike through the stock pipeline —
**no platform gates**, matching the proposal's step 3.

| Function | What you see |
| --- | --- |
| `g3d.line / tri_fill` | The base primitives |
| `g3d.cube(x, y, z, size, color, alpha?)` / `g3d.box(... w, h, d ...)` | The boxes (center position, raylib convention) |
| `g3d.sphere / cylinder / cone / pyramid / capsule / torus` | The round solids (cylinder takes `r_top`, `r_bottom`; torus is a 24x12 mesh around Y) |
| `g3d.plane(x, y, z, w, len, color, alpha?)` / `g3d.grid(slices, spacing)` | Ground surfaces (grid centers on the origin) |
| `g3d.floor(name, scroll_x, scroll_y)` | The image as a scrolling textured ground quad (REPEAT wrap tiles it; the wrap flag is invisible to 2D draws, which only sample inside 0..1) |
| `g3d.extrude(points, x, y, z, depth, color)` | A 2D outline (flat `{x, z, ...}` table, the shared ear clip) made solid between `y` and `y + depth` |
| `g3d.lathe(profile, x, y, z, color)` | A flat `{radius, height, ...}` profile spun into a vase or tower (20 segments/ring) |
| `g3d.tube(points3d, r, color)` | A circle swept along a flat `{x, y, z, ...}` polyline on parallel-transport frames (12 segments/ring; degenerate tangents skip their gap instead of emitting NaN) |
| `g3d.terrain(heights, columns, spacing, color)` | A heightfield grid (row-major, raised at `y = -height`, centered on the origin) |
| `g3d.planet(name, x, y, z, r)` | A textured UV sphere (14 rings x 20 slices, REPEAT wrap at the seam) |
| `g3d.billboard(name, x, y, z, scale?)` | A sprite that always faces the camera |

Colors stay palette slots resolved through the same `shape_color` path as
the 2D fills. Face shading stays flat this wave (raylib's primitives carry
one color per draw); the shading-from-one-color rule lives in the faux 3D
wave where the fork owns the geometry. Yaw/pitch on solids stay planned —
they need the matrix-stack pass (see the build order below).

Demo: `examples/usagi_shapes/` — TAB (or BTN5) cycles four pages (wave 1
sheet, wave 2, faux 3D, g3d). Smokes: `USAGI_SHAPES_SMOKE=1` (the wave-1
sheet probes + the fire band) and `USAGI_SHAPES3D_SMOKE=1` (the g3d page:
cube-center and sky probes plus a scene-activity count — both exit nonzero
on failure). `examples/android` probes every new family on all platforms
(v1.7 rows, 144 pass / 0 fail on desktop GL).

## Build order (from the proposal, annotated)

1. **Prove the model:** burst, trail, glow, ribbon (+ bolt, shockwave,
   slash, popup). **Done in wave 1** — all three call kinds covered by the
   one store.
2. **Finish the 2D set:** wave 2 above, then the shape batch variants that
   follow the existing naming (`*_rot_fills`, `tapers_fill`, ...). **The
   effects landed; the batched plurals of the new fills stay planned** —
   the singular path is the hot one for the demo densities here.
3. **Start 3D:** line, tri_fill, cube, sphere — depth + shading tested on
   web and Android. **Done: the whole g3d core landed at once** (the base
   solids, the round solids, the ground, and all four builders), verified
   by the 3D smoke on desktop GL software rendering; the GLES runs ride the
   same probe rows in `examples/android`.
4. **Expand 3D:** the remaining matrix-stack work — per-solid yaw/pitch,
   `g3d.camera` interpolation, and light/shade variants — stays planned.

## Engineering notes (the parts that bit)

- **Winding:** raylib culls back faces (front = GL_CCW in clip space, post
  Y-flip ortho). Every fill goes through `fill_polygon`, which normalizes
  the winding (fan fast path for convex, ear clip for concave), so callers
  can pass points in any order. The same rule drives `img_quad`'s
  emission, which computes the quad's shoelace area and reverses the fan
  when it is clockwise on screen.
- **One mesh per shape:** fills and strokes resolve to a single closed
  polygon; alpha < 1 never self-blends. `poly_grad`'s bands share their
  clip edges exactly (points ON the clip line count as inside), so bands
  neither gap nor double-blend.
- **`sin_cos` order:** Rust's `f32::sin_cos` returns `(sin, cos)` — the
  taper cap generation flipped its caps until the headless geometry test
  caught it. Geometry core tests live next to the code (paths.rs).
- **Fire/Follow render seam:** the frame's draw scope renders the store
  after the game's `_draw` returns, with the camera still live (world
  coordinates) and before the flash/transition overlays. Rust-only — no
  Lua closure runs there. The seam now receives the image library too,
  because `shatter`'s shards are texture rects drawn at render time (the
  spawn only reads the texture dims).
- **Engine-owned randomness:** a store-local xorshift (seeded from the
  engine clock) precomputes spawn states; bolt re-rolls per frame from a
  clock+coordinate mix. No Lua-visible RNG, no seeds to manage. Wave 2's
  ambients drop even the xorshift — pure clock+phase functions.
- **The ambient texture state leak:** raylib's untextured 3D primitives
  (`DrawCube` and friends) do NOT bind a texture — they ride whatever is
  currently bound in the rlgl batch. A custom textured emission (`floor`,
  `planet`) that leaves the user texture bound makes every later cube
  sample that texture with stale UVs — the smoke caught it as an invisible
  cube. Every custom emission now resets to `rlGetTextureIdDefault()`.
- **Depth without gates:** the game RT's depth renderbuffer (allocated by
  raylib's LoadRenderTexture) is what makes wave 4 work unchanged on GLES
  — the probe cube sits in front of a wall drawn first, and the smoke's
  center pixel stays the cube's color, which is the depth proof.
- **Custom meshes never fight culling:** torus/extrude/lathe/tube/terrain
  emission wraps `rlDisableBackfaceCulling` / `rlEnableBackfaceCulling`, so
  a winding bug can only ever double-draw, never vanish. The tube's
  parallel-transport frames carry per-ring normals and skip gaps whose
  tangent or binormal degenerated (unit-tested on an L-shaped spine for
  NaN-free output).
- **The smoke's probe rows are layout contracts:** a HUD string over the
  `rect_rot_fill` probe row flips the read to WHITE and cascades (the
  failed probe aborts the frame before the Fire spawns, so the band check
  reads 0 -> 0). The demo keeps page 1's HUD probe-clean and moves the
  page indicator to the other pages; the live bolt — whose branch jitter
  is clock-seeded and can dip into the fire band — parks during the smoke,
  exactly like the live trail already did.
