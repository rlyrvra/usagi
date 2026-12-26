-- === shapes ===

-- shapes module (wave 1 + the wave-2 poly_grad, docs/0112) -------------------
-- The usagi_shapes draw surface from src/core/api/gfx/paths.rs on LOVE 11.5
-- APIs, installed onto the shared `gfx` table. The gfx domain packs first
-- (deps) and creates the table, so this file only adds functions to it;
-- core.lua provides the registry helpers the engine's shape draws resolve
-- through: snap (round-half-up), set_color / rgb (palette slots), and the
-- Bresenham pair rasterize_line_into / draw_points.
--
-- Ported semantics (paths.rs is ground truth):
-- - One mesh per shape. Fills go through the engine's fill_polygon (fan
--   fast path for convex, ear clip for concave) so alpha < 1 never
--   double-blends a seam, and either input winding works (love does not
--   backface-cull, so the engine's winding swaps are recorded as no-ops).
-- - Angles are radians, 0 = +x, positive sweeps clockwise on screen
--   (y is down). a1 <= a0 draws nothing; sweeps past a full turn clamp
--   to 2*pi.
-- - Engine constants: RING_SEGS = 48 ring samples (doubled past 64 px),
--   MITER_LIMIT = 4 for the offset-ring strokes, 24 bands for poly_grad.
--
-- shim approx notes (each marked inline): thin outlines rasterize the
-- sampled path through the core Bresenham into GL_POINTS instead of the
-- engine's GL_LINE_STRIP, and _ex widths snap to whole pixels (1px rides
-- the thin path) -- both follow the established domains/gfx.lua convention
-- of avoiding Love's anti-aliased line mode. thin pie outlines stroke only
-- the closing radius (the engine's open line strip does too).

-- LuaJIT-safe locals (5.1: no integer division, no bitwise operators).
local floor = math.floor
local sqrt  = math.sqrt
local abs   = math.abs
local cos   = math.cos
local sin   = math.sin
local max   = math.max
local min   = math.min
local unpack = unpack or table.unpack

-- Engine constants (paths.rs).
local MITER_LIMIT = 4.0   -- miter length limit (x half-width) before bevel
local RING_SEGS   = 48    -- full-circle sample count for generated rings
local BANDS       = 24    -- poly_grad band count along the gradient axis
local EPS         = 1e-6  -- f32::EPSILON stand-in for degenerate gates
local PI  = math.pi
local TAU = PI * 2

-- ---------------------------------------------------------------------------
-- Polygon fill core (paths.rs signed_area / is_convex / earclip /
-- fill_polygon). Points are {x, y} tables; paths are arrays of them.
-- ---------------------------------------------------------------------------

-- Signed area of a closed polygon. Positive = clockwise on screen (y is
-- down), which is the winding raylib's triangle fills want post Y-flip.
local function signed_area(pts)
  local n = #pts
  local a = 0.0
  for i = 1, n do
    local p = pts[i]
    local q = pts[i % n + 1]
    a = a + p[1] * q[2] - q[1] * p[2]
  end
  return a * 0.5
end

-- True when the polygon is convex (all turns the same sign, no zero-length
-- edge collapse). Degenerate slivers count as convex for the fan fast path.
local function is_convex(pts)
  local n = #pts
  if n < 3 then return false end
  local sign = 0
  for i = 1, n do
    local a = pts[i]
    local b = pts[i % n + 1]
    local c = pts[(i + 1) % n + 1]
    local cross = (b[1] - a[1]) * (c[2] - b[2]) - (b[2] - a[2]) * (c[1] - b[1])
    if abs(cross) >= EPS then
      local s = cross > 0 and 1 or -1
      if sign == 0 then sign = s
      elseif s ~= sign then return false end
    end
  end
  return true
end

-- Point-in-triangle (inclusive), for the ear-clip containment test.
local function point_in_tri(px, py, a, b, c)
  local d1 = (b[1] - a[1]) * (py - a[2]) - (b[2] - a[2]) * (px - a[1])
  local d2 = (c[1] - b[1]) * (py - b[2]) - (c[2] - b[2]) * (px - b[1])
  local d3 = (a[1] - c[1]) * (py - c[2]) - (a[2] - c[2]) * (px - c[1])
  local has_neg = d1 < 0 or d2 < 0 or d3 < 0
  local has_pos = d1 > 0 or d2 > 0 or d3 > 0
  return not (has_neg and has_pos)
end

-- Ear-clip a simple polygon into vertex-index triangles. Input winding is
-- normalized internally, so either winding works.
local function earclip(pts)
  local n = #pts
  local tris = {}
  if n < 3 then return tris end
  -- Normalize winding for the ear test: positive signed area in y-down
  -- screen coords is CLOCKWISE on screen -- the orientation the
  -- cross >= 0 ear test expects. Only the opposite winding reverses.
  local idx = {}
  for i = 1, n do idx[i] = i end
  if signed_area(pts) < 0 then
    local rev = {}
    for i = n, 1, -1 do rev[n - i + 1] = i end
    idx = rev
  end
  local guard = 0
  while #idx > 3 and guard < n * n + 16 do
    guard = guard + 1
    local clipped = false
    local m = #idx
    for k = 1, m do
      local i0 = idx[(k + m - 2) % m + 1]
      local i1 = idx[k]
      local i2 = idx[k % m + 1]
      local a, b, c = pts[i0], pts[i1], pts[i2]
      local cross = (b[1] - a[1]) * (c[2] - b[2]) - (b[2] - a[2]) * (c[1] - b[1])
      if cross >= -EPS then
        local contains_other = false
        for j = 1, m do
          local jj = idx[j]
          if jj ~= i0 and jj ~= i1 and jj ~= i2
             and point_in_tri(pts[jj][1], pts[jj][2], a, b, c) then
            contains_other = true
            break
          end
        end
        if not contains_other then
          tris[#tris + 1] = { i0, i1, i2 }
          table.remove(idx, k)
          clipped = true
          break
        end
      end
    end
    if not clipped then
      -- Numerically stuck (collinear runs). Fan the rest from vertex 0
      -- so the shape still draws something sane instead of hanging.
      for k = 2, #idx - 1 do
        tris[#tris + 1] = { idx[1], idx[k], idx[k + 1] }
      end
      break
    end
  end
  if #idx == 3 then
    tris[#tris + 1] = { idx[1], idx[2], idx[3] }
  end
  return tris
end

-- Emit one closed polygon as a single blended mesh with the CURRENT love
-- color. Convex polygons ride the one-call fan; concave ones ride the ear
-- clip, whose triangles share vertices exactly so a shared edge is
-- rasterized once and alpha < 1 still never doubles over a seam.
-- shim approx: the engine reverses the fan / swaps triangle verts for
-- raylib's backface culling; love culls nothing, so the winding pass is
-- a no-op here and either input winding fills the same pixels.
local function fill_polygon_raw(pts)
  local n = #pts
  if n < 3 or abs(signed_area(pts)) < EPS then return end
  if is_convex(pts) then
    local flat = {}
    for i = 1, n do
      flat[2 * i - 1] = pts[i][1]
      flat[2 * i] = pts[i][2]
    end
    love.graphics.polygon("fill", unpack(flat))
  else
    for _, t in ipairs(earclip(pts)) do
      love.graphics.polygon("fill",
        pts[t[1]][1], pts[t[1]][2],
        pts[t[2]][1], pts[t[2]][2],
        pts[t[3]][1], pts[t[3]][2])
    end
  end
end

-- fill_polygon: resolve the palette slot, then emit the mesh.
local function fill_polygon(pts, c, alpha)
  set_color(c, alpha)
  fill_polygon_raw(pts)
end

-- ---------------------------------------------------------------------------
-- Strokes: the closed offset ring, filled as one mesh (paths.rs
-- edge_normal / vertex_offsets / stroke_open / stroke_closed).
-- ---------------------------------------------------------------------------

-- Unit normal of the edge p->q, pointing to the left of travel in y-down
-- screen coords. Returns the components (zero vector for a collapsed edge).
local function edge_normal(p, q)
  local dx, dy = q[1] - p[1], q[2] - p[2]
  local len = sqrt(dx * dx + dy * dy)
  if len < EPS then return 0.0, 0.0 end
  return dy / len, -dx / len
end

-- Per-vertex offset for a polygon path: the miter of the two adjacent edge
-- normals, beveled by emitting the raw segment offsets when the miter
-- would exceed MITER_LIMIT * half. Appends one offset point for convex
-- joins and two for beveled ones; `side` flips inner/outer.
local function vertex_offsets(prev, cur, nxt, half, side, out)
  local n1x, n1y = edge_normal(prev, cur)
  local n2x, n2y = edge_normal(cur, nxt)
  -- Miter: the bisector direction scaled so the join edge sits at `half`.
  local mx, my = n1x + n2x, n1y + n2y
  local mlen = sqrt(mx * mx + my * my)
  if mlen < EPS then
    out[#out + 1] = { cur[1] + n1x * half * side, cur[2] + n1y * half * side }
    return
  end
  mx, my = mx / mlen, my / mlen
  -- cos of the half-angle between the edge normals; guard degenerate
  -- anti-parallel edges (a spike) with the bevel.
  local cos_half = abs(n1x * mx + n1y * my)
  if cos_half < 1.0 / MITER_LIMIT then
    out[#out + 1] = { cur[1] + n1x * half * side, cur[2] + n1y * half * side }
    out[#out + 1] = { cur[1] + n2x * half * side, cur[2] + n2y * half * side }
    return
  end
  local scale = half / cos_half
  out[#out + 1] = { cur[1] + mx * scale * side, cur[2] + my * scale * side }
end

-- Stroke an OPEN path (polyline, bezier, arc): flat end caps, mitered
-- joins beveled when very sharp. Returns the closed outline polygon
-- (left side forward + right side back) for fill_polygon.
local function stroke_open(path, thickness)
  local half = thickness / 2.0
  local n = #path
  if n < 2 or half <= 0 then return {} end
  local left, right = {}, {}
  for i = 1, n do
    local prev, cur, nxt
    if i == 1 then
      prev, cur, nxt = path[1], path[1], path[2]
    elseif i == n then
      prev, cur, nxt = path[n - 1], path[n], path[n]
    else
      prev, cur, nxt = path[i - 1], path[i], path[i + 1]
    end
    vertex_offsets(prev, cur, nxt, half, 1.0, left)
    vertex_offsets(prev, cur, nxt, half, -1.0, right)
  end
  for i = #right, 1, -1 do left[#left + 1] = right[i] end
  return left
end

-- Stroke a CLOSED path (poly outline, capsule-ish rings): the offset ring
-- outer side forward, inner side back, filled as one polygon.
local function stroke_closed(path, thickness)
  local half = thickness / 2.0
  local n = #path
  if n < 3 or half <= 0 then return {} end
  local outer, inner = {}, {}
  for i = 1, n do
    local prev = path[(i + n - 2) % n + 1]
    local cur = path[i]
    local nxt = path[i % n + 1]
    vertex_offsets(prev, cur, nxt, half, 1.0, outer)
    vertex_offsets(prev, cur, nxt, half, -1.0, inner)
  end
  for i = #inner, 1, -1 do outer[#outer + 1] = inner[i] end
  return outer
end

-- ---------------------------------------------------------------------------
-- Thin outlines. The engine's 1px paths ride GL_LINE_STRIP
-- (paths.rs draw_thin_path) and raylib's line-loop primitives; the shim
-- rasterizes each span through core.lua's Bresenham into GL_POINTS so
-- thin curves stay hard-pixel crisp (the gfx.line / gfx.tri convention).
-- ---------------------------------------------------------------------------

-- Thin (1px) outline of a sampled path. `closed` connects the last point
-- back to the first (the engine's line-strip close).
local function draw_thin_path(pts, closed, c, alpha)
  local n = #pts
  if n < 2 then return end
  local out = {}
  local last = closed and n or (n - 1)
  for i = 1, last do
    local p = pts[i]
    local q = pts[i % n + 1]
    rasterize_line_into(out, snap(p[1]), snap(p[2]), snap(q[1]), snap(q[2]))
  end
  -- Consecutive spans share their joint pixel; drop the duplicates so
  -- alpha < 1 does not darken joints (the engine's strips share verts).
  local compact = {}
  local lx, ly
  for i = 1, #out, 2 do
    local x, y = out[i], out[i + 1]
    if x ~= lx or y ~= ly then
      compact[#compact + 1] = x
      compact[#compact + 1] = y
      lx, ly = x, y
    end
  end
  if closed then
    local m = #compact
    if m >= 4 and compact[1] == compact[m - 1] and compact[2] == compact[m] then
      compact[m] = nil
      compact[m - 1] = nil
    end
  end
  draw_points(compact, c, alpha)
end

-- _ex stroke dispatcher, matching domains/gfx.lua's thickness style:
-- snap to whole pixels, minimum 1; 1px rides the thin path, wider widths
-- build the engine's offset ring and fill it as one polygon.
-- shim approx: the engine strokes float widths; whole-pixel widths keep
-- the outline crisp and the branch structure identical to gfx.line_ex.
local function draw_stroke_open(path, thickness, c, alpha)
  local t = max(1, snap(thickness))
  if t == 1 then return draw_thin_path(path, false, c, alpha) end
  fill_polygon(stroke_open(path, t), c, alpha)
end

local function draw_stroke_closed(path, thickness, c, alpha)
  local t = max(1, snap(thickness))
  if t == 1 then return draw_thin_path(path, true, c, alpha) end
  fill_polygon(stroke_closed(path, t), c, alpha)
end

-- ---------------------------------------------------------------------------
-- Path generators (paths.rs conventions: radians, 0 = +x, cw on screen)
-- ---------------------------------------------------------------------------

-- Flat point list {x1, y1, x2, y2, ...} -> array of {x, y}; a trailing
-- unpaired value is ignored (the proposal's rule).
local function parse_points(tbl)
  local raw = {}
  local i = 1
  while tbl[i] ~= nil do
    raw[#raw + 1] = tbl[i]
    i = i + 1
  end
  local n = floor(#raw / 2)
  local pts = {}
  for k = 1, n do
    pts[k] = { raw[2 * k - 1], raw[2 * k] }
  end
  return pts
end

-- Closed ellipse ring. Doubled sample count for large radii.
local function ellipse_points(x, y, rx, ry)
  local segs = (max(rx, ry) > 64.0) and (RING_SEGS * 2) or RING_SEGS
  local pts = {}
  for i = 0, segs - 1 do
    local a = i * TAU / segs
    pts[i + 1] = { x + rx * cos(a), y + ry * sin(a) }
  end
  return pts
end

-- Closed regular polygon: first vertex at `rotation` radians, sides >= 3.
local function ngon_points(x, y, r, sides, rotation)
  local pts = {}
  for i = 0, sides - 1 do
    local a = rotation + i * TAU / sides
    pts[i + 1] = { x + r * cos(a), y + r * sin(a) }
  end
  return pts
end

-- Open arc sweep a0..a1 (radians, clockwise on screen). Caller gates the
-- a1 <= a0 no-op; this clamps the sweep to a full turn.
local function arc_points(x, y, r, a0, a1)
  local sweep = a1 - a0
  if sweep > TAU then sweep = TAU end
  local segs = math.ceil(sweep / TAU * RING_SEGS)
  if segs < 1 then segs = 1 end
  local pts = {}
  for i = 0, segs do
    local a = a0 + sweep * i / segs
    pts[i + 1] = { x + r * cos(a), y + r * sin(a) }
  end
  return pts
end

-- Closed capsule outline: all points within r of the segment. A
-- degenerate segment is a circle.
local function capsule_points(x1, y1, x2, y2, r)
  local dx, dy = x2 - x1, y2 - y1
  local len = sqrt(dx * dx + dy * dy)
  if len < EPS then return ellipse_points(x1, y1, r, r) end
  local ux, uy = dx / len, dy / len
  local nx, ny = -uy, ux
  local half_segs = RING_SEGS / 2
  local pts = {}
  local k = 1
  -- Cap 1: from -u rotated 90deg, sweep the far semicircle around end 2.
  for i = 0, half_segs do
    local a = i * PI / half_segs
    local ca, sa = cos(a), sin(a)
    pts[k] = { x2 + r * (nx * ca - ux * sa), y2 + r * (ny * ca - uy * sa) }
    k = k + 1
  end
  for i = 0, half_segs do
    local a = i * PI / half_segs
    local ca, sa = cos(a), sin(a)
    pts[k] = { x1 + r * (-nx * ca - ux * sa), y1 + r * (-ny * ca - uy * sa) }
    k = k + 1
  end
  return pts
end

-- Closed rounded-rect outline: radius clamps to min(w, h) / 2, 0 is a
-- sharp rect, corners sampled on arcs.
local function rrect_points(x, y, w, h, radius)
  if w <= 0 or h <= 0 then return {} end
  local rad = radius
  if rad < 0 then rad = 0 end
  local half_short = min(w, h) / 2.0
  if rad > half_short then rad = half_short end
  if rad < EPS then
    return { { x, y }, { x + w, y }, { x + w, y + h }, { x, y + h } }
  end
  local corner = RING_SEGS / 4
  local quarter = PI / 2
  local pts = {}
  local k = 1
  -- Walk clockwise on screen from the top-left corner arc.
  local corners = {
    { x + rad,     y + rad,     quarter * 2.0 }, -- top-left: sweep 180..270
    { x + w - rad, y + rad,     quarter * 3.0 }, -- top-right
    { x + w - rad, y + h - rad, 0.0 },           -- bottom-right: 0..90
    { x + rad,     y + h - rad, quarter },       -- bottom-left
  }
  for c = 1, 4 do
    local cx, cy, a0 = corners[c][1], corners[c][2], corners[c][3]
    for i = 0, corner do
      local a = a0 + quarter * i / corner
      pts[k] = { cx + rad * cos(a), cy + rad * sin(a) }
      k = k + 1
    end
  end
  return pts
end

-- Quadratic bezier samples (one control point): RING_SEGS + 1 points.
local function bez2_points(x1, y1, cx, cy, x2, y2)
  local pts = {}
  for i = 0, RING_SEGS do
    local t = i / RING_SEGS
    local u = 1.0 - t
    pts[i + 1] = {
      u * u * x1 + 2.0 * u * t * cx + t * t * x2,
      u * u * y1 + 2.0 * u * t * cy + t * t * y2,
    }
  end
  return pts
end

-- Cubic bezier samples (two control points): RING_SEGS + 1 points.
local function bez3_points(x1, y1, c1x, c1y, c2x, c2y, x2, y2)
  local pts = {}
  for i = 0, RING_SEGS do
    local t = i / RING_SEGS
    local u = 1.0 - t
    pts[i + 1] = {
      u * u * u * x1 + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * x2,
      u * u * u * y1 + 3.0 * u * u * t * c1y + 3.0 * u * t * t * c2y + t * t * t * y2,
    }
  end
  return pts
end

-- ---------------------------------------------------------------------------
-- usagi_shapes wave-1 geometry (paths.rs): rotated / tapered / star /
-- spline outlines for the fills below.
-- ---------------------------------------------------------------------------

-- Rotated rect corners. Rotation is radians about the rect CENTER;
-- (x, y) is the unrotated top-left, matching gfx.rect_fill's anchor,
-- so rotation 0 draws the same pixels.
local function rect_rot_points(x, y, w, h, rotation)
  local cx, cy = x + w / 2.0, y + h / 2.0
  local s, c = sin(rotation), cos(rotation)
  local hw, hh = w / 2.0, h / 2.0
  -- corners (-hw,-hh), (hw,-hh), (hw,hh), (-hw,hh) spun about the center
  return {
    { cx - hw * c + hh * s, cy - hw * s - hh * c },
    { cx + hw * c + hh * s, cy + hw * s - hh * c },
    { cx + hw * c - hh * s, cy + hw * s + hh * c },
    { cx - hw * c - hh * s, cy - hw * s + hh * c },
  }
end

-- Ellipse outline rotated about its center.
local function elli_rot_points(x, y, rx, ry, rotation)
  local s, c = sin(rotation), cos(rotation)
  local ring = ellipse_points(x, y, rx, ry)
  for i = 1, #ring do
    local p = ring[i]
    local dx, dy = p[1] - x, p[2] - y
    ring[i] = { x + dx * c - dy * s, y + dx * s + dy * c }
  end
  return ring
end

-- Tapered stadium outline: the band between two end caps with radii r1
-- (at p1) and r2 (at p2). Convex for any radii pair, so the fill rides
-- the fan. A degenerate zero-length segment draws the circle of
-- max(r1, r2) -- the same fallback capsule_points uses.
local function taper_points(x1, y1, x2, y2, r1, r2)
  local dx, dy = x2 - x1, y2 - y1
  local len = sqrt(dx * dx + dy * dy)
  if len < EPS then
    local r = max(r1, r2)
    return ellipse_points(x1, y1, r, r)
  end
  local dirx, diry = dx / len, dy / len
  local nx, ny = dy / len, -dx / len  -- left of travel, y-down
  local cap_segs = RING_SEGS / 2
  local pts = {}
  local k = 1
  -- Cap at p2: left side -> outward tip -> right side.
  for i = 0, cap_segs do
    local t = PI / 2.0 - PI * i / cap_segs
    local st, ct = sin(t), cos(t)
    pts[k] = { x2 + r2 * (ct * dirx + st * nx), y2 + r2 * (ct * diry + st * ny) }
    k = k + 1
  end
  -- Right side back to p1's cap, then the p1 cap: right side -> tip
  -- (bulging away from p2) -> left side, closing the loop.
  for i = 0, cap_segs do
    local t = -PI / 2.0 + PI * i / cap_segs
    local st, ct = sin(t), cos(t)
    pts[k] = { x1 + r1 * (-ct * dirx + st * nx), y1 + r1 * (-ct * diry + st * ny) }
    k = k + 1
  end
  return pts
end

-- Star outline: `tips` alternating outer/inner radii (2*tips vertices).
-- Concave for tips >= 3, so the fill rides the ear clip; the winding
-- normalization in fill_polygon handles either sweep direction.
local function star_points(x, y, r_out, r_in, tips, rotation)
  if tips < 2 then tips = 2 end
  local n = tips * 2
  local pts = {}
  for i = 0, n - 1 do
    local a = rotation + i * PI / tips
    local r = (i % 2 == 0) and r_out or r_in
    pts[i + 1] = { x + r * cos(a), y + r * sin(a) }
  end
  return pts
end

-- Catmull-Rom through the control points, 12 samples per segment. An open
-- path duplicates the ends as virtual neighbours (the standard end rule);
-- a closed loop wraps, so the curve passes through the first point again.
local SPLINE_PER = 12
local function spline_points(ctrl, closed)
  local n = #ctrl
  local out = {}
  if n < 2 then
    for i = 1, n do out[i] = ctrl[i] end
    return out
  end
  local segs = closed and n or (n - 1)
  -- 0-based neighbour lookup: wraps when closed, clamps when open.
  local function get(i)
    if closed then
      return ctrl[(i % n) + 1]  -- Lua's floored % keeps i >= 0 in range
    end
    if i < 0 then i = 0 end
    if i > n - 1 then i = n - 1 end
    return ctrl[i + 1]
  end
  local k1 = 1
  for s = 0, segs - 1 do
    local p0, p1, p2, p3 = get(s - 1), get(s), get(s + 1), get(s + 2)
    for k = 0, SPLINE_PER - 1 do
      local t = k / SPLINE_PER
      local t2 = t * t
      local t3 = t2 * t
      out[k1] = {
        0.5 * ((2.0 * p1[1])
          + (-p0[1] + p2[1]) * t
          + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2
          + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3),
        0.5 * ((2.0 * p1[2])
          + (-p0[2] + p2[2]) * t
          + (2.0 * p0[2] - 5.0 * p1[2] + 4.0 * p2[2] - p3[2]) * t2
          + (-p0[2] + 3.0 * p1[2] - 3.0 * p2[2] + p3[2]) * t3),
      }
      k1 = k1 + 1
    end
  end
  out[k1] = closed and ctrl[1] or ctrl[n]
  return out
end

-- Annulus band between the two radii of a centered arc stroke. Inner 0
-- collapses to the sector through the center -- the same shape raylib's
-- DrawRing degenerates to.
-- shim approx: the engine rides raylib's DrawRing; we fill the sampled
-- annulus polygon (outer arc forward + inner arc back) through the shared
-- fill core, so alpha < 1 stays seam-free and wide strokes read identical.
local function fill_arc_band(x, y, r, a0, a1, thickness, c, alpha)
  local inner = r - thickness / 2.0
  if inner < 0 then inner = 0.0 end
  local outer = r + thickness / 2.0
  local pts = arc_points(x, y, outer, a0, a1)
  if inner <= 0 then
    pts[#pts + 1] = { x, y }
  else
    local in_arc = arc_points(x, y, inner, a0, a1)
    for i = #in_arc, 1, -1 do pts[#pts + 1] = in_arc[i] end
  end
  fill_polygon(pts, c, alpha)
end

-- ===========================================================================
-- Wave-1 outlines (paths.rs)
-- ===========================================================================

-- gfx.elli: thin ellipse outline, center (x, y), radii rx and ry.
-- shim approx: the engine rides raylib's DrawEllipseLines; we sample the
-- RING_SEGS ring and rasterize it through the Bresenham, so the thin
-- ellipse is hard-pixel crisp like gfx.circ.
function gfx.elli(x, y, rx, ry, c, alpha)
  if rx <= 0 or ry <= 0 then return end
  draw_thin_path(ellipse_points(snap(x), snap(y), rx, ry), true, c, alpha)
end

-- gfx.elli_fill: filled ellipse. Scanline span fill (filled rectangles are
-- exact), matching gfx.circ_fill's technique.
-- shim approx: the engine's DrawEllipse is a sampled fan; the span fill
-- lands the same pixels without anti-aliased edges.
function gfx.elli_fill(x, y, rx, ry, c, alpha)
  if rx <= 0 or ry <= 0 then return end
  set_color(c, alpha)
  x, y = snap(x), snap(y)
  for dy = -floor(ry), floor(ry) do
    local k = 1.0 - dy * dy / (ry * ry)
    if k < 0 then k = 0 end
    local dx = floor(rx * sqrt(k) + 0.5)
    if dx >= 0 then
      love.graphics.rectangle("fill", x - dx, y + dy, 2 * dx + 1, 1)
    end
  end
end

-- gfx.elli_ex: thick ellipse outline, the offset ring of the sampled
-- ellipse filled as one mesh.
function gfx.elli_ex(x, y, rx, ry, thickness, c, alpha)
  if rx <= 0 or ry <= 0 then return end
  draw_stroke_closed(ellipse_points(x, y, rx, ry), thickness, c, alpha)
end

-- gfx.ngon: thin regular polygon outline, sides >= 3, first vertex at
-- `rotation`. shim note: fractional `sides` snap (the engine's type
-- wrapper raises a conversion error instead).
function gfx.ngon(x, y, r, sides, rotation, c, alpha)
  sides = snap(sides)
  if r <= 0 or sides < 3 then return end
  draw_thin_path(ngon_points(x, y, r, sides, rotation), true, c, alpha)
end

-- gfx.ngon_fill: filled regular polygon (either winding).
function gfx.ngon_fill(x, y, r, sides, rotation, c, alpha)
  sides = snap(sides)
  if r <= 0 or sides < 3 then return end
  fill_polygon(ngon_points(x, y, r, sides, rotation), c, alpha)
end

-- gfx.ngon_ex: thick regular polygon outline (the offset ring).
function gfx.ngon_ex(x, y, r, sides, rotation, thickness, c, alpha)
  sides = snap(sides)
  if r <= 0 or sides < 3 then return end
  draw_stroke_closed(ngon_points(x, y, r, sides, rotation), thickness, c, alpha)
end

-- gfx.arc: thin arc, curve only. a1 <= a0 draws nothing; the sweep clamps
-- to a full turn.
function gfx.arc(x, y, r, a0, a1, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  local sweep_end = a0 + min(a1 - a0, TAU)
  draw_thin_path(arc_points(x, y, r, a0, sweep_end), false, c, alpha)
end

-- gfx.arc_ex: centered arc stroke; a fat thickness makes ring segments.
function gfx.arc_ex(x, y, r, a0, a1, thickness, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  local t = max(1, snap(thickness))
  if t == 1 then
    local sweep_end = a0 + min(a1 - a0, TAU)
    return draw_thin_path(arc_points(x, y, r, a0, sweep_end), false, c, alpha)
  end
  fill_arc_band(x, y, r, a0, a1, t, c, alpha)
end

-- gfx.pie: thin sector outline. shim note: the arc closes through the
-- center as ONE open strip, so the thin pie strokes only the closing
-- radius -- exactly what the engine's line strip does.
function gfx.pie(x, y, r, a0, a1, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  local sweep_end = a0 + min(a1 - a0, TAU)
  local path = arc_points(x, y, r, a0, sweep_end)
  path[#path + 1] = { x, y }
  draw_thin_path(path, false, c, alpha)
end

-- gfx.pie_fill: filled sector.
-- shim approx: the engine rides raylib's DrawCircleSector; we close the
-- sampled arc through the center and fill it via the shared core (the
-- same sector; sweeps past 180 degrees ride the ear clip).
function gfx.pie_fill(x, y, r, a0, a1, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  local sweep_end = a0 + min(a1 - a0, TAU)
  local pts = arc_points(x, y, r, a0, sweep_end)
  pts[#pts + 1] = { x, y }
  fill_polygon(pts, c, alpha)
end

-- gfx.pie_ex: thick sector stroke -- the closed arc+center path through
-- the centered stroker (the miter clamp handles the two sharp corners at
-- the center).
function gfx.pie_ex(x, y, r, a0, a1, thickness, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  local sweep_end = a0 + min(a1 - a0, TAU)
  local path = arc_points(x, y, r, a0, sweep_end)
  path[#path + 1] = { x, y }
  draw_stroke_closed(path, thickness, c, alpha)
end

-- gfx.rrect: thin rounded-rect outline; radius clamps to min(w, h) / 2,
-- 0 is a sharp rect.
-- shim approx: the engine rides raylib's rounded-rect lines; we rasterize
-- the sampled RING_SEGS/4-per-corner ring through the Bresenham.
function gfx.rrect(x, y, w, h, radius, c, alpha)
  if w <= 0 or h <= 0 then return end
  draw_thin_path(rrect_points(x, y, w, h, radius), true, c, alpha)
end

-- gfx.rrect_fill: filled rounded rect.
-- shim approx: the engine rides raylib's DrawRectangleRounded; we fill
-- the sampled ring through the shared core (a convex fan).
function gfx.rrect_fill(x, y, w, h, radius, c, alpha)
  if w <= 0 or h <= 0 then return end
  fill_polygon(rrect_points(x, y, w, h, radius), c, alpha)
end

-- gfx.rrect_ex: rounded-rect stroke INWARD (the proposal's carve-out: the
-- band stays inside (x, y, w, h)) -- the nominal outline plus the outline
-- inset by the full thickness, filled as one ring.
function gfx.rrect_ex(x, y, w, h, radius, thickness, c, alpha)
  if w <= 0 or h <= 0 then return end
  local outer = rrect_points(x, y, w, h, radius)
  local t = min(max(1, snap(thickness)), min(w, h) / 2.0)
  local inner = rrect_points(x + t, y + t, w - 2.0 * t, h - 2.0 * t,
                             max(radius - t, 0.0))
  if #outer == 0 or #inner == 0 then return end
  for i = #inner, 1, -1 do outer[#outer + 1] = inner[i] end
  fill_polygon(outer, c, alpha)
end

-- gfx.capsule: thin capsule outline (all points within r of the segment;
-- equal ends give a circle).
function gfx.capsule(x1, y1, x2, y2, r, c, alpha)
  if r <= 0 then return end
  draw_thin_path(capsule_points(x1, y1, x2, y2, r), true, c, alpha)
end

-- gfx.capsule_fill: filled capsule.
function gfx.capsule_fill(x1, y1, x2, y2, r, c, alpha)
  if r <= 0 then return end
  fill_polygon(capsule_points(x1, y1, x2, y2, r), c, alpha)
end

-- gfx.capsule_ex: thick capsule outline (the offset ring).
function gfx.capsule_ex(x1, y1, x2, y2, r, thickness, c, alpha)
  if r <= 0 then return end
  draw_stroke_closed(capsule_points(x1, y1, x2, y2, r), thickness, c, alpha)
end

-- gfx.bez2: thin quadratic bezier (one control point).
function gfx.bez2(x1, y1, cx, cy, x2, y2, c, alpha)
  draw_thin_path(bez2_points(x1, y1, cx, cy, x2, y2), false, c, alpha)
end

-- gfx.bez2_ex: thick quadratic bezier (the open stroker: flat caps,
-- mitered joins).
function gfx.bez2_ex(x1, y1, cx, cy, x2, y2, thickness, c, alpha)
  draw_stroke_open(bez2_points(x1, y1, cx, cy, x2, y2), thickness, c, alpha)
end

-- gfx.bez3: thin cubic bezier (two control points).
function gfx.bez3(x1, y1, c1x, c1y, c2x, c2y, x2, y2, c, alpha)
  draw_thin_path(bez3_points(x1, y1, c1x, c1y, c2x, c2y, x2, y2), false, c, alpha)
end

-- gfx.bez3_ex: thick cubic bezier.
function gfx.bez3_ex(x1, y1, c1x, c1y, c2x, c2y, x2, y2, thickness, c, alpha)
  draw_stroke_open(bez3_points(x1, y1, c1x, c1y, c2x, c2y, x2, y2),
                   thickness, c, alpha)
end

-- gfx.polyline: thin open path (needs 2+ points).
function gfx.polyline(points, c, alpha)
  draw_thin_path(parse_points(points), false, c, alpha)
end

-- gfx.polyline_ex: thick open path (mitered joins, beveled when very
-- sharp, flat end caps).
function gfx.polyline_ex(points, thickness, c, alpha)
  draw_stroke_open(parse_points(points), thickness, c, alpha)
end

-- gfx.poly: thin closed path (needs 3+ points; do not repeat the first
-- point at the end).
function gfx.poly(points, c, alpha)
  draw_thin_path(parse_points(points), true, c, alpha)
end

-- gfx.poly_ex: thick closed path (the offset ring).
function gfx.poly_ex(points, thickness, c, alpha)
  draw_stroke_closed(parse_points(points), thickness, c, alpha)
end

-- gfx.poly_fill: filled polygon, convex or concave (either winding;
-- self-intersecting input is undefined).
function gfx.poly_fill(points, c, alpha)
  fill_polygon(parse_points(points), c, alpha)
end

-- gfx.tri_ex: stroked triangle (the missing _ex).
function gfx.tri_ex(x1, y1, x2, y2, x3, y3, thickness, c, alpha)
  draw_stroke_closed(
    { { x1, y1 }, { x2, y2 }, { x3, y3 } }, thickness, c, alpha)
end

-- gfx.tris_ex: the stroked-triangle batch; entries are
-- {x1, y1, x2, y2, x3, y3, thickness, color, alpha?}.
function gfx.tris_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.tri_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8], e[9])
  end
end

-- ===========================================================================
-- usagi_shapes wave-1 fills (docs/0112, paths.rs)
-- ===========================================================================

-- gfx.elli_rot_fill: ellipse fill spun about its center; rotation 0
-- draws the same pixels as elli_fill.
function gfx.elli_rot_fill(x, y, rx, ry, rotation, c, alpha)
  if rx <= 0 or ry <= 0 then return end
  fill_polygon(elli_rot_points(x, y, rx, ry, rotation), c, alpha)
end

-- gfx.rect_rot_fill: rect fill spun about its center; (x, y) is the
-- unrotated top-left (the same anchor as rect_fill).
function gfx.rect_rot_fill(x, y, w, h, rotation, c, alpha)
  if w <= 0 or h <= 0 then return end
  fill_polygon(rect_rot_points(x, y, w, h, rotation), c, alpha)
end

-- gfx.taper_fill: tapered band between two end caps -- limbs, tails,
-- comets. A zero-length segment draws the circle of max(r1, r2).
function gfx.taper_fill(x1, y1, x2, y2, r1, r2, c, alpha)
  if r1 <= 0 and r2 <= 0 then return end
  fill_polygon(taper_points(x1, y1, x2, y2, max(r1, 0), max(r2, 0)),
               c, alpha)
end

-- gfx.star_fill: tips alternating outer/inner radii (tips clamps to
-- >= 2) -- pickups, impacts; concave fills ride the ear clip.
function gfx.star_fill(x, y, r_out, r_in, tips, rotation, c, alpha)
  if r_out <= 0 or r_in <= 0 then return end
  tips = max(0, snap(tips))
  fill_polygon(star_points(x, y, r_out, r_in, tips, rotation), c, alpha)
end

-- gfx.chord_fill: the arc closed by its chord -- domes, liquid levels.
-- a1 <= a0 draws nothing; a full-turn sweep degrades to the disc.
function gfx.chord_fill(x, y, r, a0, a1, c, alpha)
  if r <= 0 or a1 <= a0 then return end
  fill_polygon(arc_points(x, y, r, a0, a1), c, alpha)
end

-- gfx.spline_ex: Catmull-Rom through the control points, stroked open
-- (ropes, paths; flat caps, mitered joins).
function gfx.spline_ex(points, thickness, c, alpha)
  draw_stroke_open(spline_points(parse_points(points), false),
                   thickness, c, alpha)
end

-- gfx.spline_fill: closed Catmull-Rom loop filled as one mesh -- smooth
-- blobs, islands.
function gfx.spline_fill(points, c, alpha)
  fill_polygon(spline_points(parse_points(points), true), c, alpha)
end

-- gfx.arrow: a 1px shaft to the head base plus a filled head triangle.
-- head_size is the head's length (the base half-width is half of it).
-- shim approx: the engine's shaft is a thickness-1 draw_line_ex; we ride
-- gfx.line's Bresenham for the crisp single-pixel shaft.
function gfx.arrow(x1, y1, x2, y2, head_size, c, alpha)
  local head = max(head_size, 1.0)
  local dx, dy = x2 - x1, y2 - y1
  local len = sqrt(dx * dx + dy * dy)
  if len < 1.0 then return end
  local dirx, diry = dx / len, dy / len
  local nx, ny = dy / len, -dx / len
  local bx, by = x2 - dirx * head, y2 - diry * head  -- head base
  gfx.line(x1, y1, bx, by, c, alpha)
  -- Head: apex at p2, base corners perpendicular; the fill core
  -- normalizes the winding, so any direction is safe.
  fill_polygon({
    { x2, y2 },
    { bx + nx * head / 2.0, by + ny * head / 2.0 },
    { bx - nx * head / 2.0, by - ny * head / 2.0 },
  }, c, alpha)
end

-- ===========================================================================
-- Batches (one entry-table per shape; entries are plain tables in the
-- singular's argument order, trailing alpha optional)
-- ===========================================================================

-- gfx.ellis: batch thin ellipses, entries {x, y, rx, ry, color, alpha?}.
function gfx.ellis(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.elli(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

-- gfx.ellis_ex: batch thick ellipses,
-- entries {x, y, rx, ry, thickness, color, alpha?}.
function gfx.ellis_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.elli_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.ellis_fill: batch filled ellipses,
-- entries {x, y, rx, ry, color, alpha?}.
function gfx.ellis_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.elli_fill(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

-- gfx.ngons: batch thin ngons,
-- entries {x, y, r, sides, rotation, color, alpha?}.
function gfx.ngons(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.ngon(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.ngons_ex: batch thick ngons,
-- entries {x, y, r, sides, rotation, thickness, color, alpha?}.
function gfx.ngons_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.ngon_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.ngons_fill: batch filled ngons,
-- entries {x, y, r, sides, rotation, color, alpha?}.
function gfx.ngons_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.ngon_fill(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.arcs: batch thin arcs, entries {x, y, r, a0, a1, color, alpha?}.
function gfx.arcs(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.arc(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.arcs_ex: batch centered arc strokes,
-- entries {x, y, r, a0, a1, thickness, color, alpha?}.
function gfx.arcs_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.arc_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.pies: batch thin pies, entries {x, y, r, a0, a1, color, alpha?}.
function gfx.pies(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.pie(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.pies_ex: batch thick pies,
-- entries {x, y, r, a0, a1, thickness, color, alpha?}.
function gfx.pies_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.pie_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.pies_fill: batch filled pies,
-- entries {x, y, r, a0, a1, color, alpha?}.
function gfx.pies_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.pie_fill(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.rrects: batch thin rounded rects,
-- entries {x, y, w, h, radius, color, alpha?}.
function gfx.rrects(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rrect(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.rrects_ex: batch inward rounded-rect strokes,
-- entries {x, y, w, h, radius, thickness, color, alpha?}.
function gfx.rrects_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rrect_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.rrects_fill: batch filled rounded rects,
-- entries {x, y, w, h, radius, color, alpha?}.
function gfx.rrects_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rrect_fill(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.capsules: batch thin capsules,
-- entries {x1, y1, x2, y2, r, color, alpha?}.
function gfx.capsules(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.capsule(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.capsules_ex: batch thick capsules,
-- entries {x1, y1, x2, y2, r, thickness, color, alpha?}.
function gfx.capsules_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.capsule_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.capsules_fill: batch filled capsules,
-- entries {x1, y1, x2, y2, r, color, alpha?}.
function gfx.capsules_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.capsule_fill(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

-- gfx.bez2s: batch thin quadratic beziers,
-- entries {x1, y1, cx, cy, x2, y2, color, alpha?}.
function gfx.bez2s(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.bez2(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- gfx.bez2s_ex: batch thick quadratic beziers,
-- entries {x1, y1, cx, cy, x2, y2, thickness, color, alpha?}.
function gfx.bez2s_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.bez2_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8], e[9])
  end
end

-- gfx.bez3s: batch thin cubic beziers,
-- entries {x1, y1, c1x, c1y, c2x, c2y, x2, y2, color, alpha?}.
function gfx.bez3s(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.bez3(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8], e[9], e[10])
  end
end

-- gfx.bez3s_ex: batch thick cubic beziers,
-- entries {x1, y1, c1x, c1y, c2x, c2y, x2, y2, thickness, color, alpha?}.
function gfx.bez3s_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.bez3_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8], e[9], e[10], e[11])
  end
end

-- gfx.polylines: batch thin open paths,
-- entries {points, color, alpha?}.
function gfx.polylines(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.polyline(e[1], e[2], e[3])
  end
end

-- gfx.polylines_ex: batch thick open paths,
-- entries {points, thickness, color, alpha?}.
function gfx.polylines_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.polyline_ex(e[1], e[2], e[3], e[4])
  end
end

-- gfx.polys: batch thin closed paths, entries {points, color, alpha?}.
function gfx.polys(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.poly(e[1], e[2], e[3])
  end
end

-- gfx.polys_ex: batch thick closed paths,
-- entries {points, thickness, color, alpha?}.
function gfx.polys_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.poly_ex(e[1], e[2], e[3], e[4])
  end
end

-- gfx.polys_fill: batch filled polygons, entries {points, color, alpha?}.
function gfx.polys_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.poly_fill(e[1], e[2], e[3])
  end
end

-- ===========================================================================
-- Wave-2 gradient (paths.rs clip_half_plane / draw_poly_grad)
-- ===========================================================================

-- Clips a polygon to the half-plane dot(p, n) <= c (Sutherland-Hodgman).
-- Points on the line count as inside, so adjacent bands share their edge
-- exactly and no background bleeds through the seams.
local function clip_half_plane(poly, nx, ny, c)
  local out = {}
  local n = #poly
  if n == 0 then return out end
  for i = 1, n do
    local cur = poly[i]
    local nxt = poly[i % n + 1]
    local s_cur = cur[1] * nx + cur[2] * ny - c
    local s_nxt = nxt[1] * nx + nxt[2] * ny - c
    if s_cur <= EPS then
      out[#out + 1] = cur
    end
    if (s_cur > EPS and s_nxt < -EPS) or (s_cur < -EPS and s_nxt > EPS) then
      local t = s_cur / (s_cur - s_nxt)
      out[#out + 1] = {
        cur[1] + (nxt[1] - cur[1]) * t,
        cur[2] + (nxt[2] - cur[2]) * t,
      }
    end
  end
  return out
end

-- RGB lerp between two resolved palette colors with a shared alpha
-- (paths.rs lerp_color).
local function set_grad_color(a, b, t, alpha)
  if t < 0 then t = 0 elseif t > 1 then t = 1 end
  if alpha < 0 then alpha = 0 elseif alpha > 1 then alpha = 1 end
  love.graphics.setColor(
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
    a[3] + (b[3] - a[3]) * t,
    alpha)
end

-- The poly_grad fill: the polygon clipped into BANDS along the gradient
-- axis, each band filled with the color lerped between the two palette
-- slots at the band's center. At game resolution the 24-band stack reads
-- as a smooth gradient; adjacent bands share their edges exactly, so
-- nothing bleeds through the seams and alpha < 1 never double-blends
-- inside a band.
local function draw_poly_grad(poly, ca, cb, angle, alpha)
  local dirx, diry = cos(angle), sin(angle)
  local t_min, t_max
  for i = 1, #poly do
    local t = poly[i][1] * dirx + poly[i][2] * diry
    if t_min == nil or t < t_min then t_min = t end
    if t_max == nil or t > t_max then t_max = t end
  end
  if abs(t_max - t_min) < EPS then
    -- Degenerate axis (zero extent along it): one flat fill at the mid
    -- color.
    set_grad_color(rgb(ca), rgb(cb), 0.5, alpha)
    fill_polygon_raw(poly)
    return
  end
  local col_a = rgb(ca)
  local col_b = rgb(cb)
  for k = 0, BANDS - 1 do
    local lo = t_min + (t_max - t_min) * (k / BANDS)
    local hi = t_min + (t_max - t_min) * ((k + 1) / BANDS)
    -- clip_half_plane keeps dot(p, n) <= c, so the band [lo, hi] along
    -- +dir is: dot(p, -dir) <= -lo (i.e. dot(p, dir) >= lo), then
    -- dot(p, dir) <= hi.
    local b0 = clip_half_plane(poly, -dirx, -diry, -lo)
    if #b0 >= 3 then
      local band = clip_half_plane(b0, dirx, diry, hi)
      if #band >= 3 then
        local t = ((lo + hi) * 0.5 - t_min) / (t_max - t_min)
        set_grad_color(col_a, col_b, t, alpha)
        fill_polygon_raw(band)
      end
    end
  end
end

-- gfx.poly_grad: gradient fill inside any polygon -- the polygon is
-- clipped into bands along `angle` (radians), each band's color lerped
-- between the two palette slots. Exact shared edges, alpha-safe.
function gfx.poly_grad(points, color_a, color_b, angle, alpha)
  local poly = parse_points(points)
  if #poly < 3 then return end
  draw_poly_grad(poly, color_a, color_b, angle, alpha or 1.0)
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "shapes",
  install = function(S)
    S.gfx = gfx
    S.__domains.shapes = S.gfx
  end,
}
