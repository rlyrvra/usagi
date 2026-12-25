---@meta
-- meta/gfx.lua (v1.1)
-- usagi.gfx API stubs for lua-language-server.
-- Declarations only; never executed.

---Palette slot indices `1..16`, matching `gfx.spr` and Lua array
---convention. The RGB at each slot is the default Pico-8 palette
---unless a `palette.png` overrides it. Slot `0` is `COLOR_TRUE_WHITE`
---(pure white regardless of palette); any index above the active
---palette's length renders as a magenta sentinel.
---@class Usagi.Gfx
---@field COLOR_TRUE_WHITE   integer  0
---@field COLOR_BLACK        integer  1
---@field COLOR_DARK_BLUE    integer  2
---@field COLOR_DARK_PURPLE  integer  3
---@field COLOR_DARK_GREEN   integer  4
---@field COLOR_BROWN        integer  5
---@field COLOR_DARK_GRAY    integer  6
---@field COLOR_LIGHT_GRAY   integer  7
---@field COLOR_WHITE        integer  8
---@field COLOR_RED          integer  9
---@field COLOR_ORANGE       integer  10
---@field COLOR_YELLOW       integer  11
---@field COLOR_GREEN        integer  12
---@field COLOR_BLUE         integer  13
---@field COLOR_INDIGO       integer  14
---@field COLOR_PINK         integer  15
---@field COLOR_PEACH        integer  16
gfx = {}

---Clears the screen to the given color.
---@param color integer  a gfx.COLOR_* constant
function gfx.clear(color) end

---Draws text at (x, y) in the given color. Uses the project's `font.png`
---when present, else the bundled monogram atlas (12px line height).
---Non-string values are coerced with `tostring`.
---@param text  any      value to render; string or number typical
---@param x     number   left edge in game-space pixels
---@param y     number   top edge in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.text(text, x, y, color, alpha) end

---Extended `text`: scale, rotation, and alpha. Rotation pivots around
---the center of the text's unrotated bounding box; (x, y) stays the
---top-left at `rotation = 0`. Integer scale values render crisp
---(monogram is a bitmap font with POINT filter); fractional values
---blur, so use integers unless you specifically want a smooth tween.
---@param text     any      value to render
---@param x        number   left edge in game-space pixels (unrotated bounding box)
---@param y        number   top edge in game-space pixels (unrotated bounding box)
---@param scale    number   font-size multiplier; integer recommended for crisp text
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param color    integer  a gfx.COLOR_* constant
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
---@param spacing? number  extra pixels between glyphs (default 0)
function gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing) end

---Batch text: one draw call per entry, but every string in a single FFI
---crossing. Same rendering path as `gfx.text` (user font, base size).
---Each entry is `{text, x, y, color, alpha?}`. Text is coerced via
---`tostring`, so numbers and booleans work. Use for damage numbers,
---floating labels, and any UI that emits many short strings per frame.
---@param entries table<{any, number, number, integer, number?}>
function gfx.texts(entries) end

---Draws a rectangle outline.
---@param x     number  left edge in game-space pixels
---@param y     number  top edge in game-space pixels
---@param w     number  width in pixels
---@param h     number  height in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect(x, y, w, h, color, alpha) end

---Batch rectangle outlines. Same visual result as N `gfx.rect` calls,
---one FFI crossing. Each entry is `{x, y, w, h, color, alpha?}`.
---@param entries table<{number, number, number, number, integer, number?}>
function gfx.rects(entries) end

---Draws a filled rectangle.
---@param x     number  left edge in game-space pixels
---@param y     number  top edge in game-space pixels
---@param w     number  width in pixels
---@param h     number  height in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect_fill(x, y, w, h, color, alpha) end

---Batch filled rectangles. Same visual result as N `gfx.rect_fill`
---calls, but one FFI crossing for the whole list. Each entry is
---`{x, y, w, h, color, alpha?}`; every entry carries its own color and
---optional alpha. Use for tilemaps, particle fills, heatmaps, and any
---scene with many small filled rects.
---@param entries table<{number, number, number, number, integer, number?}>
function gfx.rects_fill(entries) end

---Draws a circle outline centered at (x, y).
---@param x     number  center x in game-space pixels
---@param y     number  center y in game-space pixels
---@param r     number  radius in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ(x, y, r, color, alpha) end

---Batch circle outlines. Each entry is `{x, y, r, color, alpha?}`.
---@param entries table<{number, number, number, integer, number?}>
function gfx.circs(entries) end

---Draws a filled circle centered at (x, y).
---@param x     number  center x in game-space pixels
---@param y     number  center y in game-space pixels
---@param r     number  radius in pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ_fill(x, y, r, color, alpha) end

---Batch filled circles. Same visual result as N `gfx.circ_fill`
---calls, one FFI crossing. Each entry is `{x, y, r, color, alpha?}`.
---Use for particle systems, radar pips, and any scene that draws many
---filled dots per frame.
---@param entries table<{number, number, number, integer, number?}>
function gfx.circs_fill(entries) end

---Draws a line from (x1, y1) to (x2, y2).
---@param x1    number  start x in game-space pixels
---@param y1    number  start y in game-space pixels
---@param x2    number  end x in game-space pixels
---@param y2    number  end y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.line(x1, y1, x2, y2, color, alpha) end

---Extended `rect`: rectangle outline with a thickness param.
---@param x         number   left edge in game-space pixels
---@param y         number   top edge in game-space pixels
---@param w         number   width in pixels
---@param h         number   height in pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.rect_ex(x, y, w, h, thickness, color, alpha) end

---Batch extended rects: outline with per-entry thickness. Each entry is
---`{x, y, w, h, thickness, color, alpha?}`.
---@param entries table<{number, number, number, number, number, integer, number?}>
function gfx.rects_ex(entries) end

---Extended `circ`: circle outline with a thickness param. Stroke is
---centered on the nominal radius so concentric `circ_ex` calls at
---radii `r`, `r-1`, `r-2`, ... draw flush rings with no gaps.
---@param x         number   center x in game-space pixels
---@param y         number   center y in game-space pixels
---@param r         number   radius in pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.circ_ex(x, y, r, thickness, color, alpha) end

---Batch extended circles: centered stroke with per-entry thickness.
---Each entry is `{x, y, r, thickness, color, alpha?}`.
---@param entries table<{number, number, number, number, integer, number?}>
function gfx.circs_ex(entries) end

---Extended `line`: line with a thickness param.
---@param x1        number   start x in game-space pixels
---@param y1        number   start y in game-space pixels
---@param x2        number   end x in game-space pixels
---@param y2        number   end y in game-space pixels
---@param thickness number   stroke thickness in pixels
---@param color     integer  a gfx.COLOR_* constant
---@param alpha?    number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha) end

---Batch lines. Same visual result as N `gfx.line` calls, one FFI
---crossing. Each entry is `{x1, y1, x2, y2, color, alpha?}`. Every
---entry carries its own color and optional alpha. Use for debug
---overlays, wireframe grids, and any scene that draws many short
---segments per frame.
---@param entries table<{number, number, number, number, integer, number?}>
function gfx.lines(entries) end

---Batch extended lines: thick lines via per-entry thickness. Each
---entry is `{x1, y1, x2, y2, thickness, color, alpha?}`.
---@param entries table<{number, number, number, number, number, integer, number?}>
function gfx.lines_ex(entries) end

---Draws a triangle outline from three points.
---@param x1    number   first vertex x in game-space pixels
---@param y1    number   first vertex y in game-space pixels
---@param x2    number   second vertex x in game-space pixels
---@param y2    number   second vertex y in game-space pixels
---@param x3    number   third vertex x in game-space pixels
---@param y3    number   third vertex y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha) end

---Batch triangle outlines. Each entry is
---`{x1, y1, x2, y2, x3, y3, color, alpha?}`. Vertex order doesn't
---matter for outlines (they connect in order).
---@param entries table<{number, number, number, number, number, number, integer, number?}>
function gfx.tris(entries) end

---Draws a filled triangle from three points. Vertex order doesn't
---matter; winding is corrected internally.
---@param x1    number   first vertex x in game-space pixels
---@param y1    number   first vertex y in game-space pixels
---@param x2    number   second vertex x in game-space pixels
---@param y2    number   second vertex y in game-space pixels
---@param x3    number   third vertex x in game-space pixels
---@param y3    number   third vertex y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha) end

---Batch filled triangles. Same visual result as N `gfx.tri_fill`
---calls, one FFI crossing. Each entry is
---`{x1, y1, x2, y2, x3, y3, color, alpha?}`. Vertex winding is
---corrected per triangle as in `gfx.tri_fill`, so entry vertex order
---doesn't matter.
---@param entries table<{number, number, number, number, number, number, integer, number?}>
function gfx.tris_fill(entries) end

-- Path shapes (the 3.0 primitives proposal). Shared rules:
--   * Coordinates are game-space pixels; `color` is a gfx.COLOR_* slot.
--   * `alpha` is 0..1, default 1. A shape never blends over itself
--     (no darker joints or seams when alpha < 1).
--   * Angles are radians. 0 points +x; positive turns clockwise (y is
--     down). Arcs sweep from a0 to a1; a sweep of 2*pi or more is a
--     full turn, and a1 <= a0 draws nothing.
--   * Strokes on curves and paths are centered on the nominal edge.
--     Rounded rects stroke inward, staying inside (x, y, w, h).
--   * Zero or negative size or thickness draws nothing.
--   * Batches take one entry per shape, fields in the singular's order.

---Flat point list: {x1, y1, x2, y2, ...}. A trailing unpaired value is ignored.
---@alias Usagi.Points number[]

---Stroked triangle (fills the missing _ex).
function gfx.tri_ex(x1, y1, x2, y2, x3, y3, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, number, number, integer, number?]>
function gfx.tris_ex(entries) end

---Ellipse: center (x, y), radii rx and ry.
---@param x number
---@param y number
---@param rx number
---@param ry number
---@param color integer
---@param alpha? number
function gfx.elli(x, y, rx, ry, color, alpha) end
function gfx.elli_fill(x, y, rx, ry, color, alpha) end
function gfx.elli_ex(x, y, rx, ry, thickness, color, alpha) end
---@param entries table<[number, number, number, number, integer, number?]>
function gfx.ellis(entries) end
---@param entries table<[number, number, number, number, integer, number?]>
function gfx.ellis_fill(entries) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.ellis_ex(entries) end

---Polyline: open path, needs 2+ points.
---@param points Usagi.Points
---@param color integer
---@param alpha? number
function gfx.polyline(points, color, alpha) end
---Mitered joins (beveled when very sharp), flat end caps.
function gfx.polyline_ex(points, thickness, color, alpha) end
---@param entries table<[Usagi.Points, integer, number?]>
function gfx.polylines(entries) end
---@param entries table<[Usagi.Points, number, integer, number?]>
function gfx.polylines_ex(entries) end

---Polygon: closed path, needs 3+ points, either winding.
---@param points Usagi.Points  do not repeat the first point at the end
---@param color integer
---@param alpha? number
function gfx.poly(points, color, alpha) end
---Convex or concave. Self-intersecting input is undefined.
function gfx.poly_fill(points, color, alpha) end
function gfx.poly_ex(points, thickness, color, alpha) end
---@param entries table<[Usagi.Points, integer, number?]>
function gfx.polys(entries) end
---@param entries table<[Usagi.Points, integer, number?]>
function gfx.polys_fill(entries) end
---@param entries table<[Usagi.Points, number, integer, number?]>
function gfx.polys_ex(entries) end

---Regular polygon: `sides` >= 3, first vertex at angle `rotation`.
function gfx.ngon(x, y, r, sides, rotation, color, alpha) end
function gfx.ngon_fill(x, y, r, sides, rotation, color, alpha) end
function gfx.ngon_ex(x, y, r, sides, rotation, thickness, color, alpha) end
---@param entries table<[number, number, number, integer, number, integer, number?]>
function gfx.ngons(entries) end
---@param entries table<[number, number, number, integer, number, integer, number?]>
function gfx.ngons_fill(entries) end
---@param entries table<[number, number, number, number, integer, number, number?]>
function gfx.ngons_ex(entries) end

---Arc: curve only. `arc_ex` with a large thickness makes ring segments.
---@param x number
---@param y number
---@param r number
---@param a0 number  start angle
---@param a1 number  end angle
---@param color integer
---@param alpha? number
function gfx.arc(x, y, r, a0, a1, color, alpha) end
function gfx.arc_ex(x, y, r, a0, a1, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.arcs(entries) end
---@param entries table<[number, number, number, number, number, number, integer, number?]>
function gfx.arcs_ex(entries) end

---Pie: arc closed through the center.
function gfx.pie(x, y, r, a0, a1, color, alpha) end
function gfx.pie_fill(x, y, r, a0, a1, color, alpha) end
function gfx.pie_ex(x, y, r, a0, a1, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.pies(entries) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.pies_fill(entries) end
---@param entries table<[number, number, number, number, number, number, integer, number?]>
function gfx.pies_ex(entries) end

---Rounded rect: radius clamps to min(w, h) / 2; 0 is a sharp rect.
---@param x number
---@param y number
---@param w number
---@param h number
---@param radius number
---@param color integer
---@param alpha? number
function gfx.rrect(x, y, w, h, radius, color, alpha) end
function gfx.rrect_fill(x, y, w, h, radius, color, alpha) end
function gfx.rrect_ex(x, y, w, h, radius, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.rrects(entries) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.rrects_fill(entries) end
---@param entries table<[number, number, number, number, number, number, integer, number?]>
function gfx.rrects_ex(entries) end

---Capsule: all points within r of the segment. Equal ends give a circle.
function gfx.capsule(x1, y1, x2, y2, r, color, alpha) end
function gfx.capsule_fill(x1, y1, x2, y2, r, color, alpha) end
function gfx.capsule_ex(x1, y1, x2, y2, r, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.capsules(entries) end
---@param entries table<[number, number, number, number, number, integer, number?]>
function gfx.capsules_fill(entries) end
---@param entries table<[number, number, number, number, number, number, integer, number?]>
function gfx.capsules_ex(entries) end

---Bezier: quadratic (one control point) and cubic (two).
function gfx.bez2(x1, y1, cx, cy, x2, y2, color, alpha) end
function gfx.bez2_ex(x1, y1, cx, cy, x2, y2, thickness, color, alpha) end
function gfx.bez3(x1, y1, c1x, c1y, c2x, c2y, x2, y2, color, alpha) end
function gfx.bez3_ex(x1, y1, c1x, c1y, c2x, c2y, x2, y2, thickness, color, alpha) end
---@param entries table<[number, number, number, number, number, number, integer, number?]>
function gfx.bez2s(entries) end
---@param entries table<[number, number, number, number, number, number, number, integer, number?]>
function gfx.bez2s_ex(entries) end
---@param entries table<[number, number, number, number, number, number, number, number, integer, number?]>
function gfx.bez3s(entries) end
---@param entries table<[number, number, number, number, number, number, number, number, number, integer, number?]>
function gfx.bez3s_ex(entries) end

-- ---------------------------------------------------------------------------
-- usagi_shapes first wave (docs/usagi_shapes.md): the rotated / tapered /
-- curved fills + the effect calls. The fork's shape philosophy lives in the
-- doc: one call, one complete result - the engine owns time, randomness,
-- memory and lifetimes.
-- ---------------------------------------------------------------------------

---Rect fill spun about its center. (x, y) is the unrotated top-left (the
---same anchor as rect_fill), rotation is radians - 0 draws the same pixels.
function gfx.rect_rot_fill(x, y, w, h, rotation, color, alpha) end

---Ellipse fill spun about its center. Rotation 0 = the same pixels as
---`elli_fill`.
function gfx.elli_rot_fill(x, y, rx, ry, rotation, color, alpha) end

---Tapered band between two end caps: limbs, tails, comets. A zero-length
---segment draws the circle of max(r1, r2).
---@param x1 number  cap-1 center
---@param y1 number
---@param r1 number  cap-1 radius
---@param x2 number  cap-2 center
---@param y2 number
---@param r2 number  cap-2 radius
function gfx.taper_fill(x1, y1, x2, y2, r1, r2, color, alpha) end

---Star fill: `tips` alternating outer/inner radii (tips clamps to >= 2).
---Pickups, impacts.
function gfx.star_fill(x, y, r_outer, r_inner, tips, rotation, color, alpha) end

---Chord fill: the arc closed by its chord - domes, liquid levels. `a1 <= a0`
---draws nothing; a full-turn sweep degrades to the disc.
function gfx.chord_fill(x, y, r, a0, a1, color, alpha) end

---Arrow: a 1px shaft to the head base plus a filled head triangle.
---`head_size` is the head's length (and the base half-width is half of it).
function gfx.arrow(x1, y1, x2, y2, head_size, color, alpha) end

---Catmull-Rom through the control points: ropes, paths. `thickness` strokes
---the open curve (flat caps, mitered joins).
---@param points Usagi.Points  {x1, y1, x2, y2, ...}, 3+ points reads best
function gfx.spline_ex(points, thickness, color, alpha) end

---Closed Catmull-Rom loop filled as one mesh: smooth blobs, islands.
---@param points Usagi.Points  {x1, y1, x2, y2, ...}
function gfx.spline_fill(points, color, alpha) end

-- usagi_shapes effects: the three call kinds.

---**Draw** - call every frame. A soft light: four stacked discs, alpha
---falling off quadratically. One batch family, works on GLES too.
function gfx.glow(x, y, radius, color, alpha) end

---**Draw** - call every frame. A tapering band along a polyline: tentacles,
---slashes, streamers.
---@param points Usagi.Points  {x1, y1, x2, y2, ...}
---@param width_start number  width at the first point
---@param width_end number    width at the last point
function gfx.ribbon(points, width_start, width_end, color, alpha) end

---**Draw** - call every frame. Flickering, branching lightning between two
---points; the shape re-rolls at 15Hz from the engine clock (no seed to
---manage - the jitter is the engine's job).
function gfx.bolt(x1, y1, x2, y2, color, alpha) end

---**Fire** - call once. Sparks fly out, slow down and fade; the engine
---plays the effect to the end and removes it. World coordinates; renders
---on top of the game's own drawing.
---@param count? integer  default 18, clamped 1..48
function gfx.burst(x, y, color, count) end

---**Fire** - call once. An expanding ring that thins out (0.4s).
function gfx.shockwave(x, y, radius, color) end

---**Fire** - call once. A sword swipe: the arc grows through its sweep,
---then thins and fades (0.2s).
function gfx.slash(x, y, radius, a0, a1, color) end

---**Fire** - call once. A damage number or label that hops up and fades
---(1.1s), drawn with the user font.
---@param text string|number
function gfx.popup(text, x, y, color) end

---**Follow** - call every frame with an `id`. Remembers the recent
---positions (newest 32, 0.35s) behind anything that moves and fades out
---when the calls stop. Width tapers head -> tail.
---@param id string|number  keys the remembered positions per object
function gfx.trail(id, x, y, width, color) end

-- ---------------------------------------------------------------------------
-- usagi_shapes wave 2 (docs/0112): the remaining 2D effects. The ambients
-- are pure clock+phase functions - no RNG, reload-stable.
-- ---------------------------------------------------------------------------

---**Fire** - call once. The composite: orange sparks, gray debris, a red
---shockwave ring and a fast white flash. `size` (6..80, px) scales it all.
function gfx.explosion(x, y, size) end

---**Fire** - call once. The image breaks into a 2..5 x 2..5 grid of shards
---that launch outward from its center, spin, fall and fade (1s). `(x, y)`
---is the image's top-left, the same anchor as `gfx.img`. Missing image
---spawns nothing.
function gfx.shatter(name, x, y) end

---Draw. The image bent to four corners (card flips, floors, walls) through
---one textured quad. Corner order (x1, y1)..(x4, y4) maps to UV (0,0),
---(1,0), (1,1), (0,1); winding-normalized like every fill.
---@param name string
function gfx.img_quad(name, x1, y1, x2, y2, x3, y3, x4, y4, alpha) end

---Draw. A 1px silhouette hugging the image: the image's edge pixels stamp
---their color into empty neighbors, then the image draws on top.
---@param name string
function gfx.img_outline(name, x, y, color, alpha) end

---Draw. The image breaking into pixels: every pixel whose deterministic
---hash fell below `progress` disappears. 0 = the plain image, 1 = gone.
---@param name string
function gfx.dissolve(name, x, y, progress) end

---Draw. A gradient fill inside any polygon: the polygon is clipped into
---bands along `angle` (radians), each band's color lerped between the two
---palette slots. Exact shared edges, alpha-safe.
---@param points Usagi.Points  {x1, y1, x2, y2, ...}
function gfx.poly_grad(points, color_a, color_b, angle, alpha) end

---Draw. A pulsing laser: a wide soft body under a bright hot core.
function gfx.beam(x1, y1, x2, y2, width, color, alpha) end

---Draw. Orbiting energy: a faint core and ring plus six orbs circling on
---clock-driven phases.
function gfx.aura(x, y, radius, color, alpha) end

---Draw. Living flames: three layered blob bands (red, orange, yellow)
---cycling bottom-up inside the w x h box; (x, y) is the top-left.
function gfx.fire(x, y, w, h, alpha) end

---Draw. A rising plume: seven puffs that grow and fade on the clock.
function gfx.smoke(x, y, size, alpha) end

---Draw. A rippling surface: a sine surface over a translucent body plus
---four drifting glints. (x, y) is the top-left.
function gfx.water(x, y, w, h, color, alpha) end

---Draw. Full-screen slanted rain wrapping the game resolution.
---@param amount integer  clamp 1..220
function gfx.rain(amount) end

---Draw. Full-screen snow with a per-flake sine sway.
---@param amount integer  clamp 1..160
function gfx.snow(amount) end

---Draw. A layered, scrolling star background: three parallax layers,
---brighter and sparser in front. Negative `speed` scrolls right.
function gfx.starfield(speed) end

-- ---------------------------------------------------------------------------
-- usagi_shapes wave 3 (docs/0112): the faux 3D solids. Screen space, no
-- camera - the engine picks the face shades from the ONE color (tops
-- lighten, sides darken). The iso anchors: (x, y) is the footprint's front
-- corner; cylinder/cone anchor at the base ellipse's center and rise h.
-- ---------------------------------------------------------------------------

---An isometric block.
function gfx.iso_box(x, y, w, d, h, color, alpha) end

---An isometric pyramid (apex over the footprint's center).
function gfx.iso_pyramid(x, y, w, d, h, color, alpha) end

---A can or pillar.
function gfx.cylinder(x, y, rx, ry, h, color, alpha) end

---A cone with the apex straight above the base center.
function gfx.cone(x, y, rx, ry, h, color, alpha) end

--- Draw an individual sprite from `sprites/<name>.png` at its native
--- size. Missing names silently no-op (matches `gfx.spr`).
--- @param name string
--- @param x number
--- @param y number
--- @param alpha? number 0..1, defaults to 1
function gfx.img(name, x, y, alpha) end

--- Draw an individual sprite with flip / rotate / tint. Rotation
--- pivots around the image's center. `tint` is a palette index;
--- pass `gfx.COLOR_TRUE_WHITE` for the identity tint.
--- @param name string
--- @param x number
--- @param y number
--- @param flip_x boolean
--- @param flip_y boolean
--- @param rotation number radians
--- @param tint number palette index
--- @param alpha number 0..1
function gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha) end

--- Draw a source rect of an individual sprite at 1:1 dest scale.
function gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha) end

--- Draw a source rect of an individual sprite with full control.
function gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) end

--- True if `sprites/<name>.png` exists.
--- @param name string
--- @return boolean
function gfx.has_img(name) end

---Sets a single pixel.
---@param x     number  x in game-space pixels
---@param y     number  y in game-space pixels
---@param color integer  a gfx.COLOR_* constant
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.px(x, y, color, alpha) end

---Batch single pixels. Each entry is `{x, y, color, alpha?}`. Use for
---brush-stroke effects, per-pixel particles, and low-res rasterizers.
---@param entries table<{number, number, integer, number?}>
function gfx.pxs(entries) end

---Reads a pixel from the most recently rendered frame. Returns the
---RGB channels of the color at `(x, y)` plus the 1-based palette
---slot when the color is an exact match for an active palette entry
---(e.g. anything drawn with a `gfx.COLOR_*` constant). Returns four
---`nil`s for off-screen coordinates, or on the very first frame
---before any drawing has happened.
---
---Reads reflect the previous frame's finished image, so in-progress
---draws inside the current `_draw` aren't visible. Common uses:
---collision-by-color, fog-of-war reveals, water reflections, palette
---swap effects.
---
---PERFORMANCE: expensive on web and can drop performance.
---If you only need to sample your own sprite art, use `gfx.get_spr_px`,
---which is not expensive.
---@param x number  x in game-space pixels (0 = left edge)
---@param y number  y in game-space pixels (0 = top edge)
---@return integer? r              red channel, 0..255
---@return integer? g              green channel, 0..255
---@return integer? b              blue channel, 0..255
---@return integer? palette_index  1-based palette slot, or nil if off-palette
function gfx.get_px(x, y) end

---Draws one usagi.SPRITE_SIZE cell (default 16×16) from the loaded sheet. The sheet is
---`sprites.png` next to the game's main .lua; indices run left-to-right,
---top-to-bottom. Alpha-channel pixels render as transparent.
---@param index integer  one-based sprite index (1 = top-left cell)
---@param x     number   destination left edge in game-space pixels
---@param y     number   destination top edge in game-space pixels
---@param alpha? number   opacity in `0..1`; omit or `1.0` for opaque
function gfx.spr(index, x, y, alpha) end

---Extended `spr`: draws a sprite with required flip flags, rotation,
---tint, and alpha. Rotation pivots around the center of the sprite;
---(x, y) stays the top-left of the unrotated bounding box.
---@param index    integer  one-based sprite index (1 = top-left cell)
---@param x        number   destination left edge in game-space pixels
---@param y        number   destination top edge in game-space pixels
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the sprite; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha) end

---Reads a pixel from `sprites.png`. `index` selects a sprite cell
---(1-based, same shape as `gfx.spr`); `(x, y)` is the offset inside
---the cell, with `(0, 0)` as that cell's top-left. Returns RGB plus
---the 1-based palette slot for exact RGB matches; returns four
---`nil`s for an out-of-range index, out-of-cell coordinates, a
---project with no `sprites.png`, or a fully transparent pixel
---(`gfx.spr` draws alpha-keyed, so a transparent pixel reads as
---"nothing here" rather than as its backing RGB).
---
---Unlike `gfx.get_px`, sprite reads are deterministic and unaffected
---by draw order: handy for pixel-perfect sprite collision and for
---data-baked levels where you paint the layout into the sheet and
---read it back at startup to spawn entities.
---@param index integer  one-based sprite index (1 = top-left cell)
---@param x     number   0-based x inside the cell, in pixels
---@param y     number   0-based y inside the cell, in pixels
---@return integer? r              red channel, 0..255
---@return integer? g              green channel, 0..255
---@return integer? b              blue channel, 0..255
---@return integer? palette_index  1-based palette slot, or nil if off-palette
function gfx.get_spr_px(index, x, y) end

---Draws an arbitrary (sx, sy, sw, sh) rectangle from `sprites.png` at
---(dx, dy) at its original size. `s*` args index into the source sheet
---in pixels; `d*` args are the destination on screen.
---@param sx number  source rect left edge on `sprites.png` (pixels)
---@param sy number  source rect top edge on `sprites.png` (pixels)
---@param sw number  source rect width in pixels
---@param sh number  source rect height in pixels
---@param dx number  destination left edge in game-space pixels
---@param dy number  destination top edge in game-space pixels
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.sspr(sx, sy, sw, sh, dx, dy, alpha) end

---Extended `sspr`: source rect stretched to (dw, dh) at the destination
---with required flip flags, rotation, tint, and alpha. Rotation pivots
---around the center of the destination rect; (dx, dy) stays the
---top-left of the unrotated bounding box. All thirteen args required;
---write a thin wrapper if a particular flag combination shows up often
---in your code.
---@param sx       number   source rect left edge on `sprites.png` (pixels)
---@param sy       number   source rect top edge on `sprites.png` (pixels)
---@param sw       number   source rect width in pixels
---@param sh       number   source rect height in pixels
---@param dx       number   destination left edge in game-space pixels
---@param dy       number   destination top edge in game-space pixels
---@param dw       number   destination width in pixels (stretches the source)
---@param dh       number   destination height in pixels (stretches the source)
---@param flip_x   boolean  flip horizontally (mirror left/right) when true
---@param flip_y   boolean  flip vertically (mirror top/bottom) when true
---@param rotation number   rotation in radians; use `math.rad(deg)` for literal-degree values, `0` for none
---@param tint     integer  palette color to multiply over the sprite; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`; `1.0` is opaque
function gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) end

---Batch `sspr_ex`: same source rect and transform reused across many
---destinations. `positions` is a flat `{x1, y1, x2, y2, ...}` array of
---top-left destinations; `sw, sh` select the source rect once, and
---`dw, dh, flip_x, flip_y, rotation, tint, alpha` apply to every
---sprite. Source is sampled at the destination's center so (x, y)
---stays the visual top-left at rotation 0, same as `gfx.sspr_ex`.
---Odd-length `positions` reads as many pairs as fit; the trailing
---unpaired value is ignored.
---@param sx       number
---@param sy       number
---@param sw       number
---@param sh       number
---@param positions number[]                flat {x1, y1, x2, y2, ...}
---@param dw       number
---@param dh       number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number                  radians
---@param tint     integer
---@param alpha    number
function gfx.sspr_batch(sx, sy, sw, sh, positions, dw, dh,
                        flip_x, flip_y, rotation, tint, alpha) end

---Draws a standalone image from `sprites/<name>.png` at (x, y) at its
---native size. `.png` is appended when omitted. Missing images no-op.
---@param name  string   image name under `sprites/`, with or without `.png`
---@param x     number   destination left edge in game-space pixels
---@param y     number   destination top edge in game-space pixels
---@param alpha? number  opacity in `0..1`; omit or `1.0` for opaque
function gfx.img(name, x, y, alpha) end

---Extended `img`: flip flags, rotation about the image center, tint, alpha.
---@param name     string
---@param x        number
---@param y        number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number   radians
---@param tint     integer  palette color multiplied over the image; `gfx.COLOR_TRUE_WHITE` for none
---@param alpha    number   opacity in `0..1`
function gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha) end

---Draws an arbitrary source rect from a named image at its original size.
---@param name string
---@param sx number  source rect left edge on the image (pixels)
---@param sy number  source rect top edge on the image (pixels)
---@param sw number  source rect width in pixels
---@param sh number  source rect height in pixels
---@param dx number  destination left edge in game-space pixels
---@param dy number  destination top edge in game-space pixels
---@param alpha? number
function gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha) end

---Extended `img_sspr`: source rect stretched to (dw, dh), flipped, rotated
---about the destination center, tinted.
---@param name     string
---@param sx       number
---@param sy       number
---@param sw       number
---@param sh       number
---@param dx       number
---@param dy       number
---@param dw       number
---@param dh       number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number   radians
---@param tint     integer
---@param alpha    number
function gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) end

---Batch `img_sspr_ex`: one source rect reused across many named-image
---destinations. Same signature as `gfx.sspr_batch`, plus `name`.
---Missing images are a silent no-op, matching the singular variant.
---@param name       string
---@param sx         number
---@param sy         number
---@param sw         number
---@param sh         number
---@param positions  number[]              flat {x1, y1, x2, y2, ...}
---@param dw         number
---@param dh         number
---@param flip_x     boolean
---@param flip_y     boolean
---@param rotation   number
---@param tint       integer
---@param alpha      number
function gfx.img_sspr_batch(name, sx, sy, sw, sh, positions, dw, dh,
                            flip_x, flip_y, rotation, tint, alpha) end

---True when `sprites/<name>.png` exists and decoded.
---@param name string
---@return boolean
function gfx.has_img(name) end

---Native pixel dimensions of a named image. Returns two `nil`s when the
---image is missing — not `0, 0`.
---@param name string
---@return integer? width
---@return integer? height
function gfx.img_size(name) end

---Reads a pixel from a named `sprites/<name>.png`. Same alpha-key and
---bounds contract as `gfx.get_spr_px`: four `nil`s for a missing image,
---out-of-bounds coordinates, or a fully transparent pixel.
---@param name string
---@param x    number  0-based x inside the image, in pixels
---@param y    number  0-based y inside the image, in pixels
---@return integer? r
---@return integer? g
---@return integer? b
---@return integer? palette_index
function gfx.get_img_px(name, x, y) end

---Palette-swapped sprite draw. `swaps` maps source palette slot to target
---slot (`{[9] = 12}`); integer keys and values only. Each source pixel's
---RGB is resolved to its palette slot, remapped once (single-hop), and
---re-emitted with alpha preserved. Off-palette pixels and fully
---transparent pixels pass through untouched. An empty table draws
---exactly like `gfx.spr`. Results are cached; the cache is cleared when
---`palette.png` reloads.
---@param index integer  one-based sprite index
---@param x     number
---@param y     number
---@param swaps table<integer, integer>  slot remap, e.g. `{[9] = 12}`
---@param alpha? number
function gfx.spr_swapped(index, x, y, swaps, alpha) end

---Extended swapped sprite. `swaps` is the trailing arg, after alpha.
---@param index    integer
---@param x        number
---@param y        number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number   radians
---@param tint     integer
---@param alpha    number
---@param swaps    table<integer, integer>
function gfx.spr_swapped_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha, swaps) end

---Palette-swapped source-rect draw. See `gfx.spr_swapped` for the remap rules.
---@param sx number
---@param sy number
---@param sw number
---@param sh number
---@param dx number
---@param dy number
---@param swaps table<integer, integer>
---@param alpha? number
function gfx.sspr_swapped(sx, sy, sw, sh, dx, dy, swaps, alpha) end

---Extended swapped source-rect draw. `swaps` is the trailing arg.
---@param sx       number
---@param sy       number
---@param sw       number
---@param sh       number
---@param dx       number
---@param dy       number
---@param dw       number
---@param dh       number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number
---@param tint     integer
---@param alpha    number
---@param swaps    table<integer, integer>
function gfx.sspr_swapped_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps) end

---Palette-swapped named-image draw.
---@param name  string
---@param x     number
---@param y     number
---@param swaps table<integer, integer>
---@param alpha? number
function gfx.img_swapped(name, x, y, swaps, alpha) end

---Extended swapped named-image draw. `swaps` is the trailing arg.
---@param name     string
---@param x        number
---@param y        number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number
---@param tint     integer
---@param alpha    number
---@param swaps    table<integer, integer>
function gfx.img_swapped_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha, swaps) end

---Palette-swapped named-image source-rect draw.
---@param name string
---@param sx   number
---@param sy   number
---@param sw   number
---@param sh   number
---@param dx   number
---@param dy   number
---@param swaps table<integer, integer>
---@param alpha? number
function gfx.img_sspr_swapped(name, sx, sy, sw, sh, dx, dy, swaps, alpha) end

---Extended swapped named-image source-rect draw. `swaps` is the trailing arg.
---@param name     string
---@param sx       number
---@param sy       number
---@param sw       number
---@param sh       number
---@param dx       number
---@param dy       number
---@param dw       number
---@param dh       number
---@param flip_x   boolean
---@param flip_y   boolean
---@param rotation number
---@param tint     integer
---@param alpha    number
---@param swaps    table<integer, integer>
function gfx.img_sspr_swapped_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps) end

---Activates a post-process fragment shader. Loads `shaders/<name>.fs`
---(and optional `<name>.vs`) and runs it as the final pass when the
---game render target is blitted to the window. Pass nil to clear.
---On web the loader prefers `<name>_es.fs` (GLSL ES 100); on desktop
---it prefers `<name>.fs` (GLSL 330). Shader source live-reloads on
---save in `usagi dev`.
---@param name string|nil  shader name (file stem under `shaders/`), or nil to clear
function gfx.shader_set(name) end

---Sets a uniform on the active shader. The value type drives the
---uniform type: a number maps to float, a 2/3/4-length numeric table
---maps to vec2 / vec3 / vec4. Queues the write; the engine flushes
---queued uniforms once per frame before the post-process pass.
---@param name  string                                    uniform name as declared in the shader source
---@param value number|number[]                           float, or {x, y} / {x, y, z} / {x, y, z, w}
---Sets a uniform on the active shader (2-arg form) or on a named chain
---pass (3-arg form, P3.2: `gfx.shader_uniform("crt", "u_time", t)`). The
---3-arg form falls back to the single shader when the first arg does not
---name a chain pass. A number is a float, a 2/3/4-length numeric table is
---a vec2/3/4.
---@param name string       uniform name
---@param value number|table  float or numeric array
---@overload fun(pass: string, name: string, value: number|table)
function gfx.shader_uniform(name, value) end

---Allocates an engine-owned flat `f32` draw buffer of `capacity` slots
---(two slots per sprite: x, y). The capacity is fixed and the buffer is
---pinned for the session (v2.2.3), so the pointer handed out by
---`gfx.buffer_addr` (or `buf:addr()`) never dangles — even if the game
---drops its Lua reference.
---Fill paths (same draw API on every backend):
---- LuaJIT FFI: `local p = ffi.cast("float*", gfx.buffer_addr(buf))`,
---  then `p[k] = v` is a plain JIT-compiled store with zero engine
---  crossings.
---- Lua 5.5: `buf:put(slot, x, y)` (one crossing per sprite) or
---  `buf:pack(string.pack(...))` (one crossing per frame).
---Feed the buffer to `gfx.sspr_batch_buf` to draw it.
---@param capacity integer  f32 slot count (2 per sprite)
function gfx.buffer(capacity) end

---Returns a pointer handle to a `gfx.buffer` allocation, for
---`ffi.cast("float*", addr)`. Same as calling `buf:addr()`. v2.2.3: this is
---a lightuserdata (type "userdata"), not a number — the pointer travels in
---LuaJIT's full 64-bit slot and `ffi.cast` moves it verbatim, so it can
---never be truncated the way a Lua number (double) would above 2^53.
---@param buf userdata  a buffer from `gfx.buffer`
---@return userdata
function gfx.buffer_addr(buf) end

---Writes one sprite position into a `gfx.buffer`: `slot` is the 0-based
---sprite index, and the pair `(x, y)` lands in the sprite's two f32 slots.
---One engine crossing per sprite with no table traffic — the Lua 5.5
---equivalent of one FFI store pair. Also available under LuaJIT, where the
---FFI path stays the fastest fill. Errors when `slot` is outside the
---capacity (capacity / 2 sprites).
---@param slot integer  0-based sprite index
---@param x    number   sprite x
---@param y    number   sprite y
function buf:put(slot, x, y) end

---Bulk-fills a `gfx.buffer` from the start (slot 0) with one crossing per
---call: `bytes` is the output of `string.pack` with little-endian `f`
---fields, e.g. `buf:pack(string.pack("<" .. ("f"):rep(n * 2), x1, y1, x2,
---y2, ...))` — plain VM work between crossings. Overwrites the first
---`#bytes / 4` f32 slots from slot 0 and leaves the rest untouched. Errors
---when the byte length is not a multiple of 4 or exceeds the capacity.
---@param bytes string  little-endian f32 blob from `string.pack`
function buf:pack(bytes) end

---Draws `count` sprites from a `gfx.buffer` (x, y pairs
---starting at slot 0) with one shared source rect — the fill-buffer
---sibling of `gfx.sspr_batch`, with the same flip/rotation/tint
---semantics. `count` sprites consume `2*count` slots and must fit the
---buffer capacity. Rotation 0 draws through the direct rlgl quad path.
---@param buf       userdata  buffer from `gfx.buffer`
---@param count     number    sprite count (pairs consumed: `2*count`)
function gfx.sspr_batch_buf(buf, count, sx, sy, sw, sh, dw, dh,
                            flip_x, flip_y, rotation, tint, alpha) end

---`gfx.img_sspr_batch` + `gfx.sspr_batch_buf`: draws
---`count` sprites from a `gfx.buffer` using a named image's texture.
---@param buf       userdata  buffer from `gfx.buffer`
---@param count     number    sprite count (pairs consumed: `2*count`)
function gfx.img_sspr_batch_buf(name, buf, count, sx, sy, sw, sh, dw, dh,
                                flip_x, flip_y, rotation, tint, alpha) end


-- ---------------------------------------------------------------------------
-- GPU compute (desktop Windows/Linux; see gfx.gpu_caps)
-- ---------------------------------------------------------------------------

---Runtime GPU capability probe. Call once in `_init` and cache the
---result. `compute` is the gate for every other GPU call: when it is
---`false` (macOS, Android, web, the `gles` ES2 build) the compute/SSBO
---functions raise a catchable Lua error naming the backend, so keep a
---CPU fallback path for those targets.
---@class Usagi.GpuCaps
---@field backend string           "gl43" | "gl33" | "gles2" | "webgl2"
---@field gl string|nil            context version, e.g. "4.5" (desktop only)
---@field compute boolean          true when the compute pipeline is usable
---@field compute_invocations integer|nil  GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS
---@field compute_group integer[]|nil      GL_MAX_COMPUTE_WORK_GROUP_SIZE per axis
---@field particles boolean                true when the shader particle pool
---                                        is usable (desktop GL 3.3+; see
---                                        `gfx.gpu_part_init`)
---@return Usagi.GpuCaps
function gfx.gpu_caps() end

---Compiles a compute shader from GLSL 430 source and returns a program
---handle. Raises a catchable error when compute is unavailable or the
---shader fails to compile/link (the GL compiler log prints to stdout).
---Wrap in `pcall` for graceful degradation. Unload with
---`gfx.compute_unload` or just let the handle drop.
---Requires `#version 430 core`; declare storage with
---`layout(std430, binding = N) buffer Name { float data[]; };` where N
---matches the slot in `gfx.compute_dispatch`'s buffer list.
---@param source string  GLSL 430 compute source (`#version 430 core`)
---@return userdata program
function gfx.compute_load(source) end

---Deletes a compute program returned by `gfx.compute_load`. Handles are
---also GC-unloaded, so an explicit unload before dropping the last
---reference is optional.
---@param program userdata  a program from `gfx.compute_load`
function gfx.compute_unload(program) end

---Sets a uniform on a compute program. Same value grammar as
---`gfx.shader_uniform`: a number is a float, a 2/3/4-length numeric
---table is vec2/3/4. Uniforms are program state — set them once in
---`_init` or per frame before `gfx.compute_dispatch`.
---@param program userdata  a program from `gfx.compute_load`
---@param name     string    uniform name as declared in the shader source
---@param value    number|number[]  float or vec2/vec3/vec4
function gfx.compute_uniform(program, name, value) end

---Dispatches a compute shader. `gx * gy * gz` workgroups run, each sized
---by the shader's `layout(local_size_x = ...)` declaration; size groups
---against `gfx.gpu_caps().compute_group` / `compute_invocations`.
---`buffers` is an optional array of SSBOs; entry 1 binds to
---`binding = 0`, entry 2 to `binding = 1`, and so on (up to 8). An
---all-zero group count is a no-op. Barriers are handled by the engine:
---every dispatch orders the previous one's writes, and draws/readbacks
---order the latest writes, so no Lua-side `glMemoryBarrier` exists.
---@param program userdata  a program from `gfx.compute_load`
---@param gx number  workgroups along x (whole number >= 0)
---@param gy number  workgroups along y (whole number >= 0)
---@param gz number  workgroups along z (whole number >= 0)
---@param buffers userdata[]|nil  SSBOs to bind at 0..n-1 for the dispatch
function gfx.compute_dispatch(program, gx, gy, gz, buffers) end

---Allocates a shader storage buffer (SSBO). `size_bytes` must be a whole
---multiple of 4 (std430 float arrays). `init` optionally fills the start
---of the buffer from a `string.pack` blob (little-endian `f` fields —
---same packing as `buf:pack`); the rest zeroes. `usage` is a GL
---performance hint: "stream" (GPU rewrites every frame), "dynamic"
---(GPU rewrites sometimes; default) or "static" (GPU writes once).
---Layout is yours: the only engine-fixed layout is the one
---`gfx.gpu_points_draw` reads (see its doc).
---@param size_bytes number      byte capacity, multiple of 4
---@param init string|nil        `string.pack` blob for the buffer head
---@param usage string|nil       "stream" | "dynamic" | "static"
---@return userdata ssbo
function gfx.ssbo_create(size_bytes, init, usage) end

---Uploads a `string.pack` blob into an SSBO at `offset_bytes` (multiple
---of 4). Errors when the span is unaligned, not a multiple of 4, or
---past the buffer's end.
---@param ssbo userdata        a buffer from `gfx.ssbo_create`
---@param offset_bytes number  destination byte offset (multiple of 4)
---@param data string          little-endian f32 blob from `string.pack`
function gfx.ssbo_write(ssbo, offset_bytes, data) end

---Reads `count_bytes` (multiple of 4) from an SSBO as a Lua string,
---starting at `offset_bytes` (default 0). Decode with
---`string.unpack("<f", ...)`. Readbacks synchronize the GPU and stall
---the pipeline — use them for debugging and one-shot results, not the
---per-frame loop (the draw path reads the SSBO directly on the GPU).
---@param ssbo userdata        a buffer from `gfx.ssbo_create`
---@param count_bytes number   how many bytes to read (multiple of 4)
---@param offset_bytes number|nil  source byte offset (multiple of 4, default 0)
---@return string data
function gfx.ssbo_read(ssbo, count_bytes, offset_bytes) end

---GPU-to-GPU copy between two SSBOs: `count_bytes` (multiple of 4) from
---`src` at `src_offset_bytes` into `dst` at `dst_offset_bytes`. No CPU
---round-trip — the backbone of ping-pong (double-buffered) sims.
---@param src userdata         source buffer
---@param dst userdata         destination buffer
---@param count_bytes number   byte count (multiple of 4)
---@param src_offset_bytes number|nil  default 0
---@param dst_offset_bytes number|nil  default 0
function gfx.ssbo_copy(src, dst, count_bytes, src_offset_bytes, dst_offset_bytes) end

---Returns the byte capacity of an SSBO.
---@param ssbo userdata  a buffer from `gfx.ssbo_create`
---@return integer bytes
function gfx.ssbo_size(ssbo) end

---Deletes an SSBO. Handles are also GC-unloaded, so an explicit unload
---before dropping the last reference is optional.
---@param ssbo userdata  a buffer from `gfx.ssbo_create`
function gfx.ssbo_unload(ssbo) end

---Draws `count` particles as one draw call, reading the SSBO directly in
--- the vertex shader (vertex pulling): the GPU expands one quad per
---particle from `gl_VertexID`, positions and colors come from the
---buffer, and the CPU never touches the geometry. Must be called inside
---`_draw` like every other gfx draw. Requires `6 * count` bytes-worth of
---floats in the buffer.
---Layout contract (binding 0, std430): 6 f32 per particle at
---`index * 6` — `x`, `y` (quad center, game-space pixels) then `r`,
---`g`, `b`, `a` (0..1). Anything past `count` is ignored.
---@param ssbo userdata  buffer holding the particle state
---@param count number   particle count (whole number >= 0)
---@param size number    quad edge in game-space pixels (0 skips the draw)
---@param mode integer|nil  0 = square (default), 1 = circle
function gfx.gpu_points_draw(ssbo, count, size, mode) end


-- ---------------------------------------------------------------------------
-- GPU batch draws (desktop Windows/Linux; see gfx.gpu_caps)
-- ---------------------------------------------------------------------------

---The GPU twins of the CPU geometric batches (`gfx.pxs`, `gfx.lines`,
---`gfx.rects_fill`, `gfx.circs_fill`, `gfx.tris_fill`): one data buffer of
---flattened batch entries in, ONE draw call out, colors resolved through
---the active palette exactly like the CPU path (slot 0 = true white,
---out-of-range = magenta, the trailing alpha 0..1 multiplies the slot's
---own alpha). Positions round the same way, filled triangles get the same
---winding fix, and draw order is painter's order like every engine draw.
---Must be called inside `_draw`; requires GL 4.3 (probe
---`gfx.gpu_caps().compute` and keep the CPU batch call as fallback).
---The row is the Lua batch entry flattened, in field order:
---  gpu_pxs_draw        {x, y, c, a}                     -> 4 floats/entry
---  gpu_lines_draw      {x1, y1, x2, y2, c, a}           -> 6 floats/entry
---  gpu_rects_fill_draw {x, y, w, h, c, a}               -> 6 floats/entry
---  gpu_circs_fill_draw {x, y, r, c, a}                 -> 5 floats/entry
---  gpu_tris_fill_draw  {x1, y1, x2, y2, x3, y3, c, a}   -> 8 floats/entry
---Entries past `count` are ignored; `count` 0 skips the draw.
---
---Two buffer forms for the first argument:
---
---  1. An SSBO (`gfx.ssbo_create` + `gfx.ssbo_write`): the game fills GL
---     storage itself and owns one SSBO per draw slot. Pack the rows with
---     `string.pack("<f...", ...)` (lua55, chunked) or the FFI float array
---     (LuaJIT), then `gfx.ssbo_write` once per kind per frame.
---  2. A `gfx.buffer` userdata (v2.1 staging form): the engine copies the
---     buffer's floats into an internally managed staging SSBO and draws
---     from it. Fill it through `buf:put` / `buf:pack` (lua55) or via
---     `ffi.cast("float*", gfx.buffer_addr(buf))` (LuaJIT) — then just call
---     `gfx.gpu_pxs_draw(buf, count)`. One buffer per kind survives the
---     whole session, so steady state allocates nothing and holds nothing
---     beyond the fill buffers themselves.
---
---@param src userdata  SSBO with the flattened entries, or a `gfx.buffer` to stage
---@param count number  entry count (whole number >= 0)
function gfx.gpu_pxs_draw(src, count) end

---GPU twin of `gfx.lines`: 1px lines with rounded endpoints, GL_LINES —
---the same primitives raylib's DrawLine submits. See `gfx.gpu_pxs_draw`
---for the row layout, the SSBO vs `gfx.buffer` forms, and platform story.
---@param src userdata
---@param count number
function gfx.gpu_lines_draw(src, count) end

---GPU twin of `gfx.rects_fill`: filled rects from the rounded top-left
---over the rounded (w, h). See `gfx.gpu_pxs_draw`.
---@param src userdata
---@param count number
function gfx.gpu_rects_fill_draw(src, count) end

---GPU twin of `gfx.circs_fill`: a true disc of radius `r` centered on the
---rounded (x, y) (raylib's CPU circle fans a 36-gon — sub-pixel edge
---pixels can differ, coverage intent is identical). See
---`gfx.gpu_pxs_draw`.
---@param src userdata
---@param count number
function gfx.gpu_circs_fill_draw(src, count) end

---GPU twin of `gfx.tris_fill`: filled triangles, verts rounded, winding
---fixed shader-side so callers pass points in any order. See
---`gfx.gpu_pxs_draw`.
---@param src userdata
---@param count number
function gfx.gpu_tris_fill_draw(src, count) end

---GPU twin of `gfx.sspr_batch_buf` at rotation 0: one source rect, one
---tint, `count` destinations from flat (x, y) pairs — one draw call for
---the whole sprite field. The texture, source-rect UVs (negative
---`sw`/`sh` flip exactly like the CPU path) and tint resolve through the
---same palette lookup as the geometric GPU batches. Rotation stays on the
---CPU path. Requires GL 4.3; see `gfx.gpu_pxs_draw`. The first argument
---accepts an SSBO (game fills GL storage) or a `gfx.buffer` (v2.1
---staging form — the engine stages internally; the buffer layout is the
---same `(x, y)` pairs `gfx.sspr_batch_buf` reads).
---@param src userdata    SSBO or `gfx.buffer` of (x, y) pairs
---@param count number    sprite count (whole number >= 0)
---@param sx number       source rect x
---@param sy number       source rect y
---@param sw number       source rect width (negative flips X)
---@param sh number       source rect height (negative flips Y)
---@param dw number       destination width
---@param dh number       destination height
---@param flip_x boolean
---@param flip_y boolean
---@param tint number     palette slot (0 = true white, the identity tint)
---@param alpha number    0..1 opacity multiplier
function gfx.gpu_sspr_draw(ssbo, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, tint, alpha) end


-- ---------------------------------------------------------------------------
-- GPU image binding (desktop Windows/Linux; see gfx.gpu_caps)
-- ---------------------------------------------------------------------------

---Binds the root sprite sheet's texture to an image unit so a compute
---shader can read or write its texels in place (image load/store). The
---shader declares the image at the matching unit:
---`layout(rgba8, binding = N) uniform image2D u_img;` — the layout format
---qualifier must match the texture's GL internal format (the default
---`"auto"` uses the texture's own recorded format; pass an explicit
---format name when the driver's auto-mapping is not image-compatible).
---`access` is "read" (GL_READ_ONLY, the safe default) or "read_write"
---(the write path). `format` is "auto" (default) or one of the
---uncompressed raylib pixel-format names: grayscale, gray_alpha, r5g6b5,
---r8g8b8, r5g5b5a1, r4g4b4a4, r8g8b8a8, r32, r32g32b32, r32g32b32a32,
---r16, r16g16b16, r16g16b16a16. Up to 8 units (0..7). Bindings persist
---until `gfx.image_unbind` — unbind when the compute work is done. The
---engine barriers every dispatch, so compute image writes are visible to
---later draws (`gfx.spr` / `gfx.img`) and later dispatches without any
---Lua-side barrier. Requires GL 4.3.
---@param unit number     image unit 0..7 (whole number)
---@param access string|nil  "read" (default) | "read_write"
---@param format string|nil  "auto" (default) | uncompressed format name
function gfx.sheet_bind(unit, access, format) end

---Binds a named image's texture to an image unit (see `gfx.sheet_bind`
---for the full contract). Errors when no image is loaded under `name` —
---unlike `gfx.img`, which silently skips a missing image, a bind cannot
---silently leave the unit stale.
---@param name string     image name as loaded into `gfx.img`
---@param unit number     image unit 0..7 (whole number)
---@param access string|nil  "read" (default) | "read_write"
---@param format string|nil  "auto" (default) | uncompressed format name
function gfx.image_bind(name, unit, access, format) end

---Unbinds an image unit (0..7). Safe to call on an already-unbound unit.
---@param unit number  image unit 0..7
function gfx.image_unbind(unit) end


-- ---------------------------------------------------------------------------
-- GPU particle pool (desktop GL 3.3+; see gfx.gpu_caps().particles)
-- ---------------------------------------------------------------------------

---A spawn-and-forget particle pool whose simulation runs in the VERTEX
---SHADER, so every desktop GL 3.3+ context gets GPU particles — including
---macOS — with no compute requirement and no per-frame CPU or Lua work
---after spawn. Motion is closed-form kinematics baked at spawn time:
---position = start + velocity + acceleration integrated analytically with
---linear drag, and size / rotation / palette-color mix / alpha all lerp on
---the normalized age. One `gfx.gpu_part_draw` call issues ONE instanced
---draw for the whole pool; dead particles collapse in the shader.
---On GL 4.3 builds (gfx.gpu_caps().compute) the compute layer adds up to 8
---attractor force fields, integrated per frame on the GPU and added to the
---closed-form base as an additive displacement. On Android/web/gles the
---whole surface raises catchable errors and `particles` is false — degrade
---with the CPU fallback (dandelion.lua, gfx.pxs).
---Example: `examples/gpu/dandelion_gpu`, `examples/gpu/gpu_part_expansion`.
---v2: init RETURNS a pool HANDLE (1-based) and pushes a NEW pool (up to 8
---live) instead of replacing the old one; the trailing opts table sets the
---pool's blend and clock: `{ blend = "alpha"|"add", time_scale = n }` —
---"add" makes the pool glow (additive), time_scale 0 freezes it and 0.5
---runs slow-mo. Every other call takes a trailing optional handle and
---defaults to the pool init'd last.
---@param cap integer   pool size 1..=100000 (whole number; draw cost scales
---                     with the cap, not the alive count)
---@param opts? table   { blend = "alpha"|"add", time_scale = number }
---@return integer handle  1-based; pass it to the other calls' trailing arg
function gfx.gpu_part_init(cap, opts) end

---Spawns particles from spec table(s) and returns the count accepted. Pass
---one spec or an array of specs; a completely empty table errors (the
---classic "empty particle list" bug). A batch larger than the pool errors
---instead of overwriting itself; when the pool is FULL the ring overwrites
---the oldest slot (dandelion "evict_oldest"). Spec fields (all optional,
---numbers unless noted; color slots follow gfx.px — 0 is COLOR_TRUE_WHITE):
---  x, y          start position (0, 0)
---  vx, vy        initial velocity px/s (0)
---  ax, ay        acceleration px/s^2 (0) — gravity, pull
---  drag          linear drag 1/s, 0 = none; solved analytically (0)
---  life          seconds > 0 (1)
---  size, size_end  px across, lerped over life (3, size)
---  rot, rot_end  radians, lerped over life (0, rot) — squares show it
---  color, color_end  palette slots mixed over life (0, color)
---  alpha, alpha_end  0..1, lerped over life (1, alpha)
---  shape         "square" | "disc" | "ring" | "spark" ("square")
---  ring_w        ring stroke px, min 1 (1)
---  flicker       0..1 alpha sparkle per particle (0)
---v2 fields — the spawn helpers (a burst is one call, not 500 tables):
---  count         clones the spec N times, sweeping the helpers below (1)
---  angle         direction in radians, 0 = +x, clockwise on screen; with
---                `spread` the clones sweep the cone evenly (0)
---  spread        cone width in radians (0)
---  speed         px/s; number or {min, max} (jittered per clone); DERIVES
---                vx/vy when present (no default — absent keeps vx/vy)
---  life          also accepts {min, max} for per-clone jitter (1)
---  delay         seconds before birth; the particle waits invisible
---                until the clock passes now+delay (0)
---v2 fields — turbulence (stateless, vertex-shader-safe):
---  turb          px amplitude of a sine swirl keyed on age (0)
---  turb_freq     swirl frequency Hz (2)
---  ease          0 linear, 1 smoothstep, 2 ease-out, 3 ease-in — the
---                curve for size/rot/color/alpha lerps (0)
---"spark" stretches along the CURRENT velocity (hot core cooling out);
---motion must be expressible as (vx, vy, ax, ay, drag) — per-frame chunk
---wiggle stays in CPU systems like dandelion.lua.
---@param specs table        one spec or an array of specs
---@param pool? integer      1-based handle from gpu_part_init (default:
---                          the pool init'd last)
---@return integer count
function gfx.gpu_part_spawn(specs, pool) end

---Number of particles whose life has not expired. Counts the pool's CPU
---mirror; call it when you need the number, not every frame.
---@param pool? integer  1-based handle (default: the pool init'd last)
---@return integer alive
function gfx.gpu_part_count(pool) end

---Kills every particle immediately (slots keep their ring cursor) and
---clears the attractor displacement state. Attractors themselves stay —
---use `gfx.gpu_part_attractor_clear` for those.
---@param pool? integer  1-based handle (default: the pool init'd last)
function gfx.gpu_part_clear(pool) end

---Draws the whole pool as ONE instanced call inside `_draw`, like every
---other gfx draw. Painter's order is yours: call it where your layering
---wants the particles — one pool per layer position (dust behind, sparks
---in front). On GL 4.3 builds this also advances the attractor
---simulation (one dispatch when attractors are active, barriers included).
---@param pool? integer  1-based handle (default: the pool init'd last)
function gfx.gpu_part_draw(pool) end

---Changes a pool's time scale live: 0 freezes (hitstop), 0.5 slow-mo,
---1 restores. The closed-form integration reads the scale at draw, so
---pausing and resuming cost nothing and stay consistent with the clock.
---@param scale number   finite >= 0
---@param pool? integer  1-based handle (default: the pool init'd last)
function gfx.gpu_part_time_scale(scale, pool) end

---Unloads a pool's GL objects and holes the handle (init reuses freed
---slots). At most 8 pools are live at once.
---@param pool? integer  1-based handle (default: the pool init'd last)
function gfx.gpu_part_free(pool) end

---Adds one attractor force field to a pool and returns its STABLE id —
---v2: re-aim it with `gpu_part_attractor_set`, free the slot with
---`gpu_part_attractor_remove` (later ids keep their numbers). Positive
---`strength` attracts, negative repels; `radius` 0 means infinite range,
---otherwise the force falls off linearly to zero at the radius edge.
---Requires the compute layer (gfx.gpu_caps().compute); errors naming the
---backend without it. At most 8 fields at once.
---@param x number         field center x (game-space px)
---@param y number         field center y
---@param strength number  px/s^2 at the center, signed
---@param radius number    falloff radius, 0 = infinite
---@param pool? integer    1-based handle (default: the pool init'd last)
---@return integer id     stable; reuse in set/remove
function gfx.gpu_part_attractor(x, y, strength, radius, pool) end

---Re-aims an existing attractor (follow the cursor or a player without
---rebuilding the set). Errors on an unknown id.
---@param id integer       the id gpu_part_attractor returned
---@param x number         new field center x
---@param y number         new field center y
---@param strength number  new strength (signed)
---@param radius number    new falloff radius
---@param pool? integer    1-based handle (default: the pool init'd last)
function gfx.gpu_part_attractor_set(id, x, y, strength, radius, pool) end

---Frees an attractor slot (holes: later ids keep their numbers).
---@param id integer       the id gpu_part_attractor returned
---@param pool? integer    1-based handle (default: the pool init'd last)
function gfx.gpu_part_attractor_remove(id, pool) end

---Removes every attractor field. Particles keep their accumulated
---displacement; the state decays as the particles expire.
---@param pool? integer  1-based handle (default: the pool init'd last)
function gfx.gpu_part_attractor_clear(pool) end

---Begins a scissor clip inside the current render target, in game pixels.
---Stack depth 1: a second begin before clip_end is a catchable error. The
---rect clamps to the RT bounds. Auto-closes at frame end; a clip begun in
---_draw must still be ended by the game or the frame-end guard clears it.
---@param x number  top-left x (game pixels)
---@param y number  top-left y
---@param w number  width (> 0)
---@param h number  height (> 0)
function gfx.clip_begin(x, y, w, h) end

---Ends the active clip. No-op when nothing is active.
function gfx.clip_end() end

---Creates a named render target (P3.1), queued and created next frame
---(the engine owns the GL handle). Up to 8 concurrent targets. POINT
---filter by default; `opts.filter = "linear"` opts into smooth sampling.
---Re-creating a name replaces it.
---@param name string   the registry name
---@param w number      width in pixels (> 0)
---@param h number      height in pixels (> 0)
---@param opts? table   `{ filter = "point"|"linear" }`
function gfx.target_new(name, w, h, opts) end

---Switches drawing to the named target. While a target is open, draw
---calls speak TARGET pixels (the camera does not follow; targets are
---separate buffers). Nesting an open target is a catchable error.
---Unclosed targets reset at frame end.
---@param name string  the registry name
function gfx.target_begin(name) end

---Ends the open target and returns to the previous buffer (the main RT
---at the bottom of the stack). Nothing open is a catchable error.
function gfx.target_end() end

---Blits the named target's texture into the current draw scope at its
---native size. alpha is the optional opacity (0..1, default 1).
---@param name string    the registry name
---@param x number       destination x in the current scope's pixels
---@param y number       destination y
---@param alpha? number  opacity 0..1
function gfx.target_draw(name, x, y, alpha) end

---True when the named target exists in the registry (creation is
---deferred: `gfx.target_new` applies next frame, so gate the first
---`gfx.target_begin` on this).
---@param name string  the registry name
---@return boolean
function gfx.target_exists(name) end

---The named target's `(width, height)`. Errors name the registry when
---the target does not exist.
---@param name string  the registry name
---@return number w, number h
function gfx.target_size(name) end

---Reads one pixel from the named target (GPU-to-CPU copy per call).
---Returns `r, g, b, a`; out-of-range reads zero.
---@param name string  the registry name
---@param x number     pixel x
---@param y number     pixel y
---@return number r, number g, number b, number a
function gfx.target_px(name, x, y) end

---Sets an ORDERED shader chain (P3.2): up to 4 named passes applied in
---order at blit time over ping-ponged intermediates. Replaces any single
---`gfx.shader_set` (last call wins, documented). `nil` returns to the
---shader_set semantics. Uniforms route per pass via the 3-arg form of
---`gfx.shader_uniform`.
---@param names table|nil  array of shader names, or nil to clear
function gfx.shader_chain(names) end

---Queues a per-sprite shader load (P3.3): `shaders/<name>.fs` with the
---`_es` platform fallback, optional `<name>.vs`. Applied next frame (the
---same deferral as `gfx.target_new`); failures log and leave the pool
---untouched. Pool entries live for the session.
---@param name string  shader name under `shaders/`
function gfx.sprite_shader_load(name) end

---Binds a loaded sprite shader to everything drawn between here and
---`gfx.sprite_shader_set(nil)` - the engine's BeginShaderMode equivalent,
---across immediate draws, the vb fast path, shapes, and text. The scope
---persists across frames (the frame-end drop resets the GL binding so the
---engine overlays stay clean) and survives target switches (program state
---is context-global); F5 clears it. Errors when the name is not loaded
---yet (`sprite_shader_load` applies next frame).
---@param name string|nil  shader name, or nil to end the scope
function gfx.sprite_shader_set(name) end

---Sends a uniform to the ACTIVE sprite shader, or (3-arg form) to a
---loaded shader by name - the same additive routing as
---`gfx.shader_uniform`. Values: a number or a 2/3/4-number table.
---Custom shaders name their sampler `texture0` and may declare
---`uniform mat4 mvp` (the batch sets it per flush).
---@param a string    uniform name (or shader name in the 3-arg form)
---@param b number|table  value (or uniform name in the 3-arg form)
---@param c number|table|nil  value in the 3-arg form
function gfx.sprite_shader_uniform(a, b, c) end

---The active sprite shader name, or nil (read-back).
---@return string|nil name
function gfx.sprite_shader_active() end

---Whole-palette theme swaps (P2.13). Registers (or replaces) a named
---palette. Colors are a dense 1..n array; slot 1 gets `colors[1]`, slot 2
---`colors[2]`, and so on. Each color is a `0xRRGGBB` integer or a
---`"#rgb"` / `"#rrggbb"` string; alpha is always opaque. Re-defining a
---name replaces its palette 1:1 - no rename, same slots.
---@param name string  palette name, e.g. `"night"`
---@param colors table  dense 1..n array of 0xRRGGBB integers or `#rrggbb` strings
function gfx.palette_define(name, colors) end

---Swaps the whole active palette to a named one (P2.13). The palette is
---swapped 1:1 by slot index - slot numbers keep their meaning, every
---palette-resolved color (shapes, text, tints, particles) shows the new
---RGBs immediately, and the sprite sheet + named images re-bake to the
---new palette so art follows the theme. Same-length palettes keep the
---1:1 promise; a shorter palette leaves its past-end slots at their old
---RGBs. Refused inside `_draw` (catchable) - call from `_init` or
---`_update`. The recolor cache clears, so `*_swapped` draws rebuild
---against the new palette.
---@param name string  name registered with `gfx.palette_define`
function gfx.palette_use(name) end

---Back to the boot palette (Pico-8 or `palette.png`) - the palette the
---art was authored against. Same re-bake contract as `palette_use`.
function gfx.palette_reset() end

---The active palette's name, or nil when the boot palette is showing.
---@return string|nil name
function gfx.palette_active() end

---Every registered palette name, sorted.
---@return string[] names
function gfx.palette_names() end

---Reads a palette back as `#rrggbb` strings, one per slot (slot 1 first).
---With `name` nil, reads the ACTIVE palette (or the boot palette when no
---theme is showing). The editor's picker rows and theme-debug HUDs start
---here.
---@param name? string  palette name, or nil for the active one
---@return string[] colors
function gfx.palette_colors(name) end
