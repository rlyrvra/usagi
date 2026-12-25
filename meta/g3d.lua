---@meta
-- meta/g3d.lua (v1.0)
-- usagi g3d API stubs for lua-language-server.
-- Declarations only; never executed.

-- The usagi_shapes wave-4 true 3D surface (docs/0112-usagi-shapes.md):
-- 3D drawn INTO the game's render target through the stock pipeline,
-- depth-tested on desktop GL, web GLES and Android GLES alike — no
-- platform gates. A default camera ((0, 6, 9) looking at the origin,
-- fovy 45) means the first call just works; `g3d.camera` exists only to
-- change the view and persists across frames, like the 2D camera. Every
-- call is a Draw kind: legal inside `_draw`, a catchable error outside.
-- Colors are palette slots with the uniform trailing alpha. Every call
-- opens mode-3D, draws, and closes, so 2D and 3D draws interleave freely.
g3d = {}

---Set the session 3D camera (persists across frames until changed).
---@param px number  eye position x
---@param py number  eye position y
---@param pz number  eye position z
---@param tx number  look-at x
---@param ty number  look-at y
---@param tz number  look-at z
---@param fov? number  vertical fov in degrees, default 45
function g3d.camera(px, py, pz, tx, ty, tz, fov) end

---A 1px line between two 3D points.
function g3d.line(x1, y1, z1, x2, y2, z2, color) end

---A filled triangle (one mesh, the shared palette tint).
function g3d.tri_fill(x1, y1, z1, x2, y2, z2, x3, y3, z3, color) end

---A cube; `(x, y, z)` is the CENTER, `size` is all three extents.
function g3d.cube(x, y, z, size, color, alpha) end

---A box; `(x, y, z)` is the center, `w`/`h`/`d` the extents.
function g3d.box(x, y, z, w, h, d, color, alpha) end

---A sphere (raylib's default rings/slices).
function g3d.sphere(x, y, z, r, color, alpha) end

---A cylinder with separate top/bottom radii, standing on +y.
function g3d.cylinder(x, y, z, r_top, r_bottom, h, color, alpha) end

---A cone (a zero-top cylinder), apex up.
function g3d.cone(x, y, z, r, h, color, alpha) end

---A 4-sided pyramid; `w` is the base side, the apex rises `h`.
function g3d.pyramid(x, y, z, w, h, color, alpha) end

---A capsule standing on +y: the sphere caps sit at +/- h/2.
function g3d.capsule(x, y, z, r, h, color, alpha) end

---A torus around the Y axis: major radius `r`, tube radius `tube`
---(24x12 segments, built in-engine, culling-safe).
function g3d.torus(x, y, z, r, tube, color, alpha) end

---A ground plane (an XZ quad) centered at the point.
function g3d.plane(x, y, z, w, len, color, alpha) end

---A reference grid centered on the origin (raylib's grid, clamped 1..64
---slices).
function g3d.grid(slices, spacing) end

---The named image as a scrolling textured ground quad (4x4 units at
---y = 0): the UVs offset by the scroll (mod-1 tiling on REPEAT wrap).
---Sets the texture's wrap mode — invisible to 2D draws, which only
---sample inside 0..1. Missing image is a silent no-op.
---@param name string
function g3d.floor(name, scroll_x, scroll_y) end

---A 2D outline (flat `{x, z, ...}` table, >= 3 pairs) extruded between
---`y` and `y + depth` at the anchor: caps from the shared ear clip, one
---quad per outline edge.
---@param points Usagi.Points
function g3d.extrude(points, x, y, z, depth, color) end

---A flat `{radius, height, ...}` profile (radius >= 0) spun around the Y
---axis at the anchor: one ring of 20 segments per profile point, quads
---between consecutive rings. A vase or tower from a handful of pairs.
---@param profile Usagi.Points
function g3d.lathe(profile, x, y, z, color) end

---A circle of radius `r` swept along a flat `{x, y, z, ...}` polyline on
---parallel-transport frames (12 segments/ring); degenerate tangents skip
---their gap instead of emitting NaN vertices.
---@param points3d Usagi.Points
function g3d.tube(points3d, r, color) end

---A heightfield grid: `heights` is a flat row-major table of
---`rows x columns` entries, raised at `y = -height`, cells of `spacing`
---units, centered on the origin. Two triangles per cell.
---@param heights Usagi.Points
function g3d.terrain(heights, columns, spacing, color) end

---The named image wrapped onto a UV sphere (14 rings x 20 slices, REPEAT
---wrap at the seam). Missing image is a silent no-op.
---@param name string
function g3d.planet(name, x, y, z, r) end

---The named image as a sprite that always faces the camera (raylib's
---billboard). `scale` defaults to 1. Missing image is a silent no-op.
---@param name string
function g3d.billboard(name, x, y, z, scale) end
