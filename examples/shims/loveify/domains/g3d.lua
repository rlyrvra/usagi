-- === g3d ===

-- g3d module (wave 4) -------------------------------------------------------
-- The usagi_shapes wave-4 `g3d` surface (docs/0112): true 3D drawn into the
-- game RT, composing with the 2D world exactly like any other draw. Port of
-- src/core/api/gfx/g3d.rs. A default camera means the first call shows
-- something -- g3d.cube(0, 0, 0, 1, gfx.COLOR_RED) renders immediately;
-- g3d.camera exists only to change the view.
--
-- Engine contract carried over:
-- - The session camera persists across frames (same rule as the 2D
--   camera); defaults to pos (0, 6, 9), target (0, 0, 0), fov 45 degrees,
--   up (0, 1, 0).
-- - Every color argument is a palette slot resolved through the same path
--   as the 2D fills (slot + trailing alpha). Face shading stays flat.
-- - Custom meshes never fight the winding: the engine disables backface
--   culling for them. Love draws both winding orders anyway, so the shim
--   inherits the same "no silent nothing" behavior.
--
-- shim approx (rendering model): the engine rides raylib's BeginMode3D
-- (GPU depth buffer). The shim projects each triangle on the CPU (the same
-- lookAt + perspective math, near 0.01 / far 1000, aspect GAME_W/GAME_H),
-- clips at the near plane, painter-sorts far-to-near and fills through
-- love.graphics.polygon -- so 2D and 3D calls interleave freely like the
-- engine's mode-3D, and interpenetrating solids resolve per triangle.
-- The TEXTURED draws (floor / planet / billboard) take the Mesh path with
-- the real view-projection transform (love.graphics.replaceTransform) and
-- love.graphics.setDepthMode("lessequal", true) when the shim canvas has a
-- depth buffer, restoring 2D state after every call.

g3d = {}

-- ---------------------------------------------------------------------------
-- Camera state (the session camera, persisted across frames)
-- ---------------------------------------------------------------------------

local DEFAULT_FOV = 45.0
local cam = { px = 0.0, py = 6.0, pz = 9.0, tx = 0.0, ty = 0.0, tz = 0.0, fovy = DEFAULT_FOV }

-- raylib's RL_CULL_DISTANCE_NEAR / FAR.
local NEAR = 0.01
local FAR = 1000.0

local function finite(v) return v == v and v ~= math.huge and v ~= -math.huge end

-- g3d.camera(px, py, pz, tx, ty, tz, fov): the session view. fov is the
-- vertical fov in degrees (raylib's fovy), default 45.
function g3d.camera(px, py, pz, tx, ty, tz, fov)
  if not (finite(px) and finite(py) and finite(pz)
      and finite(tx) and finite(ty) and finite(tz)) then
    error("g3d.camera: coordinates must be finite", 2)
  end
  local fovy = fov or DEFAULT_FOV
  if not finite(fovy) or fovy <= 0 then
    error("g3d.camera: fov must be finite and > 0", 2)
  end
  cam.px, cam.py, cam.pz = px, py, pz
  cam.tx, cam.ty, cam.tz = tx, ty, tz
  cam.fovy = fovy
end

-- ---------------------------------------------------------------------------
-- Vector / matrix math (the lookAt + perspective port of raylib's camera)
-- ---------------------------------------------------------------------------

local function sub(a, b) return a[1] - b[1], a[2] - b[2], a[3] - b[3] end
local function dot(a, b) return a[1] * b[1] + a[2] * b[2] + a[3] * b[3] end
local function cross(a, b)
  return a[2] * b[3] - a[3] * b[2], a[3] * b[1] - a[1] * b[3], a[1] * b[2] - a[2] * b[1]
end
local function norm3(x, y, z)
  local len = math.sqrt(x * x + y * y + z * z)
  if len < 1e-9 then return 0, 0, 0 end
  return x / len, y / len, z / len
end

-- Rebuilds the view basis each draw from the session camera (cheap: a few
-- dot products; no allocation-heavy matrix caching needed).
local s_right, s_up, s_fwd  -- basis vectors (tables)
local s_px, s_py, s_pz      -- eye
local s_aspect, s_f         -- aspect + 1/tan(fovy/2)
local s_gw, s_gh            -- viewport (game RT size)

local function refresh_camera()
  s_px, s_py, s_pz = cam.px, cam.py, cam.pz
  local fx, fy, fz = norm3(cam.tx - s_px, cam.ty - s_py, cam.tz - s_pz)
  -- up = (0, 1, 0); side = normalize(cross(fwd, up)); up = cross(side, fwd).
  local ux, uy, uz = 0, 1, 0
  local sx, sy, sz = norm3(fy * uz - fz * uy, fz * ux - fx * uz, fx * uy - fy * ux)
  local upx, upy, upz = cross({ sx, sy, sz }, { fx, fy, fz })
  s_fwd = { fx, fy, fz }
  s_right = { sx, sy, sz }
  s_up = { upx, upy, upz }
  s_gw = usagi.GAME_W
  s_gh = usagi.GAME_H
  s_aspect = s_gw / s_gh
  local fovy_rad = cam.fovy * math.pi / 180
  s_f = 1 / math.tan(fovy_rad * 0.5)
end

-- View-space coordinates of a world point: x = right, y = up,
-- t = forward distance (positive in front of the camera). The t axis is
-- what the near clip and the painter sort use.
local function to_view(x, y, z)
  local dx, dy, dz = x - s_px, y - s_py, z - s_pz
  return dot(s_right, { dx, dy, dz }), dot(s_up, { dx, dy, dz }), dot(s_fwd, { dx, dy, dz })
end

-- Projects one view-space point (x, y, t) to game-RT pixel coords.
-- OpenGL-style perspective: x_ndc = (f/aspect) * x / t, y_ndc = f * y / t.
local function project(x, y, t)
  local ndc_x = (s_f / s_aspect) * x / t
  local ndc_y = s_f * y / t
  return (ndc_x + 1) * 0.5 * s_gw, (1 - (ndc_y + 1) * 0.5) * s_gh
end

-- Clips a view-space triangle against the near plane (t >= NEAR),
-- Sutherland-Hodgman on the single plane; returns 0..2 triangles.
local function clip_tri_near(tri)
  local out = {}
  for i = 1, 3 do
    local a = tri[i]
    local b = tri[(i % 3) + 1]
    local ain = a[3] >= NEAR
    local bin = b[3] >= NEAR
    if ain then out[#out + 1] = a end
    if ain ~= bin then
      local f = (NEAR - a[3]) / (b[3] - a[3])
      out[#out + 1] = { a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, NEAR }
    end
  end
  if #out < 3 then return {} end
  local tris = {}
  for i = 2, #out - 1 do
    tris[#tris + 1] = { out[1], out[i], out[i + 1] }
  end
  return tris
end

-- The shared triangle pipeline: view-space clip -> project -> painter sort
-- (far first) -> polygon fills. `tris` = list of {world3, world3, world3}.
local function draw_world_tris(tris, c, alpha)
  if #tris == 0 then return end
  refresh_camera()
  local p = rgb(c)
  local a = alpha or 1.0
  if a < 0 then a = 0 end
  if a > 1 then a = 1 end
  love.graphics.setColor(p[1], p[2], p[3], a)
  -- 1) view-space clip + project. to_view returns the (x, y, t) triple as
  -- three values, so each vertex packs explicitly — a `{ to_view(...) }`
  -- table would capture all three (the 3_3_1 fix; the old wrapper + the
  -- "unpack the one-element wrappers" loop collapsed it to a bare number
  -- and the v[1][3] clip read indexed a number).
  local screen = {}
  for i = 1, #tris do
    local t = tris[i]
    local x1, y1, t1 = to_view(t[1][1], t[1][2], t[1][3])
    local x2, y2, t2 = to_view(t[2][1], t[2][2], t[2][3])
    local x3, y3, t3 = to_view(t[3][1], t[3][2], t[3][3])
    local v = {
      { x1, y1, t1 },
      { x2, y2, t2 },
      { x3, y3, t3 },
    }
    -- skip triangles fully behind the camera or past the far plane
    if not (v[1][3] < NEAR and v[2][3] < NEAR and v[3][3] < NEAR)
        and not (v[1][3] > FAR and v[2][3] > FAR and v[3][3] > FAR) then
      for _, ct in ipairs(clip_tri_near(v)) do
        local sp = {}
        local depth = 0
        for k = 1, 3 do
          local sx, sy = project(ct[k][1], ct[k][2], ct[k][3])
          sp[k] = sx
          sp[3 + k] = sy
          depth = depth + ct[k][3]
        end
        sp[7] = depth / 3
        screen[#screen + 1] = sp
      end
    end
  end
  -- 2) painter sort: far (big t) first
  table.sort(screen, function(m, n) return m[7] > n[7] end)
  -- 3) fill
  for i = 1, #screen do
    local sp = screen[i]
    love.graphics.polygon("fill", sp[1], sp[4], sp[2], sp[5], sp[3], sp[6])
  end
end

-- Parses a flat Lua table of numbers (the point/height tables).
local function parse_nums(tbl)
  local out = {}
  for _, v in ipairs(tbl) do
    out[#out + 1] = tonumber(v) or 0
  end
  return out
end

-- ---------------------------------------------------------------------------
-- The view
-- ---------------------------------------------------------------------------

-- ---------------------------------------------------------------------------
-- Base solids (CPU-projected triangle soup)
-- ---------------------------------------------------------------------------

-- A centered axis-aligned box as 12 triangles (w, h, d extents).
local function box_tris(x, y, z, w, h, d)
  local hx, hy, hz = w * 0.5, h * 0.5, d * 0.5
  -- corners
  local p000 = { x - hx, y - hy, z - hz }
  local p100 = { x + hx, y - hy, z - hz }
  local p010 = { x - hx, y + hy, z - hz }
  local p110 = { x + hx, y + hy, z - hz }
  local p001 = { x - hx, y - hy, z + hz }
  local p101 = { x + hx, y - hy, z + hz }
  local p011 = { x - hx, y + hy, z + hz }
  local p111 = { x + hx, y + hy, z + hz }
  local tris = {}
  local function quad(a, b, c, dd)
    tris[#tris + 1] = { a, b, c }
    tris[#tris + 1] = { a, c, dd }
  end
  -- -z / +z faces, -x / +x faces, -y / +y faces
  quad(p000, p100, p110, p010)
  quad(p001, p101, p111, p011)
  quad(p000, p001, p011, p010)
  quad(p100, p101, p111, p110)
  quad(p000, p001, p101, p100)
  quad(p010, p011, p111, p110)
  return tris
end

-- UV sphere as a triangle soup (rings x slices, raylib's DrawSphere uses
-- 16 x 16).
local function sphere_tris(x, y, z, r)
  local RINGS, SLICES = 16, 16
  local tris = {}
  local function pt(i, j)
    local phi = i / RINGS * math.pi
    local th = j / SLICES * math.pi * 2
    return { x + r * math.sin(phi) * math.cos(th), y + r * math.cos(phi),
      z + r * math.sin(phi) * math.sin(th) }
  end
  for i = 0, RINGS - 1 do
    for j = 0, SLICES - 1 do
      local a = pt(i, j)
      local b = pt(i + 1, j)
      local c = pt(i + 1, j + 1)
      local d = pt(i, j + 1)
      if i > 0 then tris[#tris + 1] = { a, b, c } end
      tris[#tris + 1] = { a, c, d }
    end
  end
  return tris
end

-- Cylinder / cone / pyramid: (r_top, r_bot, h, sides) at (x, y, z); the
-- engine rides raylib's DrawCylinder (slices 16, pyramid 4).
local function cyl_tris(x, y, z, r_top, r_bot, h, sides)
  local tris = {}
  local function pt(r, ang, yy)
    return { x + math.cos(ang) * r, yy, z + math.sin(ang) * r }
  end
  for s = 0, sides - 1 do
    local a0 = s / sides * math.pi * 2
    local a1 = (s + 1) / sides * math.pi * 2
    local tb0, tb1 = pt(r_top, a0, y), pt(r_top, a1, y)
    local bb0, bb1 = pt(r_bot, a0, y - h), pt(r_bot, a1, y - h)
    -- side quad (two tris; degenerate radii collapse to the cone case)
    tris[#tris + 1] = { tb0, bb0, bb1 }
    tris[#tris + 1] = { tb0, bb1, tb1 }
    -- caps (skip zero-radius caps, matching raylib's cone/pyramid)
    if r_top > 0 then tris[#tris + 1] = { tb0, tb1, { x, y, z } } end
    if r_bot > 0 then tris[#tris + 1] = { bb0, { x, y - h, z }, bb1 } end
  end
  return tris
end

-- Capsule: cylinder body + hemisphere caps, vertical along y. The engine
-- calls raylib DrawCapsule((x, y-h/2, z), (x, y+h/2, z), r, 4, 16).
-- shim approx: 16 segments around, 8 rings per hemisphere (the engine's
-- 4/16 mapping is raylib-internal; coverage intent identical).
local function capsule_tris(x, y, z, r, h)
  local tris = {}
  local y0, y1 = y - h * 0.5, y + h * 0.5
  local SEGS, CAP_RINGS = 16, 8
  local function ring(cy, rr)
    local ring_pts = {}
    for s = 0, SEGS - 1 do
      local ang = s / SEGS * math.pi * 2
      ring_pts[s] = { x + math.cos(ang) * rr, cy, z + math.sin(ang) * rr }
    end
    return ring_pts
  end
  -- body
  local r0 = ring(y0, r)
  local r1 = ring(y1, r)
  for s = 0, SEGS - 1 do
    local s1 = (s + 1) % SEGS
    tris[#tris + 1] = { r0[s], r0[s1], r1[s1] }
    tris[#tris + 1] = { r0[s], r1[s1], r1[s] }
  end
  -- caps: hemisphere rings shrinking to the poles
  local function cap(cyy, dir, base_ring)
    local prev = base_ring
    for k = 1, CAP_RINGS do
      local ang = (k / CAP_RINGS) * math.pi * 0.5
      local rr = r * math.cos(ang)
      local cy = dir > 0 and (y1 + r * math.sin(ang)) or (y0 - r * math.sin(ang))
      local cur = ring(cy, rr)
      for s = 0, SEGS - 1 do
        local s1 = (s + 1) % SEGS
        tris[#tris + 1] = { prev[s], prev[s1], cur[s1] }
        tris[#tris + 1] = { prev[s], cur[s1], cur[s] }
      end
      prev = cur
    end
    -- pole fan
    local pole = { x, dir > 0 and (y1 + r) or (y0 - r), z }
    for s = 0, SEGS - 1 do
      local s1 = (s + 1) % SEGS
      tris[#tris + 1] = { prev[s], prev[s1], pole }
    end
  end
  cap(y1, 1, r1)
  cap(y0, -1, r0)
  return tris
end

-- Torus around the Y axis: major radius r, tube radius tube. 24 major x
-- 12 minor segments = 576 triangles (the engine's exact mesh).
local function torus_tris(cx, cy, cz, r, tube)
  local MAJOR, MINOR = 24, 12
  local tris = {}
  local function ring(i, j)
    local u = i / MAJOR * math.pi * 2
    local v = j / MINOR * math.pi * 2
    local rr = r + tube * math.cos(v)
    return { cx + rr * math.cos(u), cy + tube * math.sin(v), cz + rr * math.sin(u) }
  end
  for i = 0, MAJOR - 1 do
    for j = 0, MINOR - 1 do
      local a = ring(i, j)
      local b = ring(i + 1, j)
      local c = ring(i + 1, j + 1)
      local d = ring(i, j + 1)
      tris[#tris + 1] = { a, b, c }
      tris[#tris + 1] = { a, c, d }
    end
  end
  return tris
end

-- A flat ground plane (XZ) as two triangles, centered (raylib DrawPlane).
local function plane_tris(x, y, z, w, len)
  local hx, hz = w * 0.5, len * 0.5
  local a = { x - hx, y, z - hz }
  local b = { x + hx, y, z - hz }
  local c = { x + hx, y, z + hz }
  local d = { x - hx, y, z + hz }
  return { { a, b, c }, { a, c, d } }
end

-- Extrudes a 2D outline (the XZ plane, points relative to (x, z)) between
-- y and y + depth: cap polygons from the shared ear clip, one quad per
-- outline edge. pts must be >= 3 points.
local function earclip(pts)
  -- Faithful copy of the engine's shared ear clip (paths.rs polygon_tris
  -- -> the shim shapes.lua port): convex fan fast path + ear clipping.
  local n = #pts
  if n < 3 then return {} end
  -- signed area / winding
  local area = 0
  for i = 1, n do
    local j = (i % n) + 1
    area = area + (pts[i][1] * pts[j][2] - pts[j][1] * pts[i][2])
  end
  if math.abs(area) < 1e-12 then return {} end
  local function inside(px, py, a, b, c)
    local d = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2])
    if math.abs(d) < 1e-12 then return false end
    local w1 = ((b[2] - a[2]) * (px - a[1]) + (a[1] - b[1]) * (py - a[2])) / d
    local w2 = ((c[2] - b[2]) * (px - b[1]) + (b[1] - c[1]) * (py - b[2])) / d
    local w3 = 1 - w1 - w2
    return w1 >= -1e-9 and w2 >= -1e-9 and w3 >= -1e-9
  end
  local idx = {}
  for i = 1, n do idx[i] = i end
  if area < 0 then
    -- reverse to CCW
    local rev = {}
    for i = n, 1, -1 do rev[#rev + 1] = idx[i] end
    idx = rev
  end
  local tris = {}
  local guard = 0
  while #idx > 3 and guard < 4096 do
    guard = guard + 1
    local clipped = false
    for k = 1, #idx do
      local i0 = idx[(k - 2) % #idx + 1]
      local i1 = idx[(k - 1) % #idx + 1]
      local i2 = idx[k % #idx + 1]
      local a, b, c = pts[i0], pts[i1], pts[i2]
      local d = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2])
      if d > 1e-12 then
        local ok = true
        for _, j in ipairs(idx) do
          if j ~= i0 and j ~= i1 and j ~= i2 and inside(pts[j][1], pts[j][2], a, b, c) then
            ok = false
            break
          end
        end
        if ok then
          tris[#tris + 1] = { a, b, c }
          table.remove(idx, (k - 1) % #idx + 1)
          clipped = true
          break
        end
      end
    end
    if not clipped then break end
  end
  if #idx == 3 then
    tris[#tris + 1] = { pts[idx[1]], pts[idx[2]], pts[idx[3]] }
  end
  return tris
end

local function extrude_tris(pts, x, y, z, depth)
  local caps = earclip(pts)
  if #caps == 0 then return {} end
  local p3 = function(p, yy) return { x + p[1], yy, z + p[2] } end
  local out = {}
  for _, t in ipairs(caps) do
    out[#out + 1] = { p3(t[1], y), p3(t[2], y), p3(t[3], y) }
    out[#out + 1] = { p3(t[1], y + depth), p3(t[2], y + depth), p3(t[3], y + depth) }
  end
  for i = 1, #pts do
    local a = pts[i]
    local b = pts[(i % #pts) + 1]
    out[#out + 1] = { p3(a, y), p3(b, y), p3(b, y + depth) }
    out[#out + 1] = { p3(a, y), p3(b, y + depth), p3(a, y + depth) }
  end
  return out
end

-- Spins a profile (flat (radius, height) pairs, radius >= 0) around the Y
-- axis at (x, y, z): one ring of 20 segments per profile point, quads
-- between consecutive rings.
local function lathe_tris(profile, cx, cy, cz)
  local SEGS = 20
  if #profile < 2 then return {} end
  local out = {}
  local function ring(k, i)
    local r, h = profile[k][1], profile[k][2]
    local a = i / SEGS * math.pi * 2
    return { cx + r * math.cos(a), cy + h, cz + r * math.sin(a) }
  end
  for k = 1, #profile - 1 do
    for i = 0, SEGS - 1 do
      local a = ring(k, i)
      local b = ring(k, i + 1)
      local c = ring(k + 1, i + 1)
      local d = ring(k + 1, i)
      out[#out + 1] = { a, b, c }
      out[#out + 1] = { a, c, d }
    end
  end
  return out
end

-- Sweeps a circle of radius r along a 3D polyline (parallel transport
-- frames): one ring of 12 segments per point, quads between rings.
-- Degenerate (zero-length) tangents collapse -- the builder skips quads
-- whose tangent vanished rather than emitting NaN vertices.
local function tube_tris(pts, r)
  local SEGS = 12
  if #pts < 2 then return {} end
  -- tangents per point (central difference inside, one-sided at ends)
  local tangents = {}
  for i = 1, #pts do
    local a = pts[i - 1] or pts[i]
    local b = pts[i + 1] or pts[i]
    local tx, ty, tz = b[1] - a[1], b[2] - a[2], b[3] - a[3]
    local nx, ny, nz = norm3(tx, ty, tz)
    tangents[i] = { nx, ny, nz }
  end
  -- initial normal: any vector perpendicular to the first tangent
  local t0 = tangents[1]
  local seed = math.abs(t0[2]) < 0.9 and { 0, 1, 0 } or { 1, 0, 0 }
  local nx, ny, nz = cross(seed, t0)
  nx, ny, nz = norm3(nx, ny, nz)
  local rings, binormals = {}, {}
  for i = 1, #pts do
    if i > 1 then
      -- Gram-Schmidt: remove the tangent component from the carried normal
      local t = tangents[i]
      local d = nx * t[1] + ny * t[2] + nz * t[3]
      nx, ny, nz = nx - t[1] * d, ny - t[2] * d, nz - t[3] * d
      nx, ny, nz = norm3(nx, ny, nz)
    end
    local bx, by, bz = cross(tangents[i], { nx, ny, nz })
    binormals[i] = math.sqrt(bx * bx + by * by + bz * bz)
    local ring_pts = {}
    for s = 0, SEGS - 1 do
      local a = s / SEGS * math.pi * 2
      local ca, sa = math.cos(a), math.sin(a)
      ring_pts[s] = {
        pts[i][1] + (nx * ca + bx * sa) * r,
        pts[i][2] + (ny * ca + by * sa) * r,
        pts[i][3] + (nz * ca + bz * sa) * r,
      }
    end
    rings[i] = ring_pts
  end
  local out = {}
  for i = 1, #rings - 1 do
    if binormals[i] > 1e-9 and binormals[i + 1] > 1e-9 then
      local r0, r1 = rings[i], rings[i + 1]
      for s = 0, SEGS - 1 do
        local s1 = (s + 1) % SEGS
        out[#out + 1] = { r0[s], r0[s1], r1[s1] }
        out[#out + 1] = { r0[s], r1[s1], r1[s] }
      end
    end
  end
  return out
end

-- A heightfield grid: heights is rows x cols (row-major), raised at
-- y = -height, cells of spacing units, centered on the origin. Two
-- triangles per cell.
local function terrain_tris(heights, cols, spacing)
  if cols == 0 or #heights < cols * 2 or spacing <= 0 then return {} end
  local rows = math.floor(#heights / cols)
  local function px(row, col)
    return {
      (col - (cols - 1) * 0.5) * spacing,
      -heights[row * cols + col + 1],
      (row - (rows - 1) * 0.5) * spacing,
    }
  end
  local out = {}
  for r = 0, rows - 2 do
    for c = 0, cols - 2 do
      local a = px(r, c)
      local b = px(r, c + 1)
      local d = px(r + 1, c)
      local e = px(r + 1, c + 1)
      out[#out + 1] = { a, b, e }
      out[#out + 1] = { a, e, d }
    end
  end
  return out
end

-- ---------------------------------------------------------------------------
-- The Lua surface
-- ---------------------------------------------------------------------------

-- g3d.line(x1, y1, z1, x2, y2, z2, color): a 3D line (1px on the game RT).
-- shim approx: both endpoints projected; no depth (lines do not write it
-- in the engine either -- raylib lines ride the same depth test, but a
-- projected hairline's z is ambiguous at pixel size).
function g3d.line(x1, y1, z1, x2, y2, z2, c)
  refresh_camera()
  local p = rgb(c)
  love.graphics.setColor(p[1], p[2], p[3], 1)
  local ax, ay, az = to_view(x1, y1, z1)
  local bx, by, bz = to_view(x2, y2, z2)
  if az < NEAR and bz < NEAR then return end
  if az < NEAR then
    local f = (NEAR - az) / (bz - az)
    ax, ay, az = ax + (bx - ax) * f, ay + (by - ay) * f, NEAR
  elseif bz < NEAR then
    local f = (NEAR - bz) / (az - bz)
    bx, by, bz = bx + (ax - bx) * f, by + (ay - by) * f, NEAR
  end
  local sx1, sy1 = project(ax, ay, az)
  local sx2, sy2 = project(bx, by, bz)
  love.graphics.line(sx1, sy1, sx2, sy2)
end

-- g3d.tri_fill(x1, y1, z1, x2, y2, z2, x3, y3, z3, color)
function g3d.tri_fill(x1, y1, z1, x2, y2, z2, x3, y3, z3, c)
  draw_world_tris({ { { x1, y1, z1 }, { x2, y2, z2 }, { x3, y3, z3 } } }, c, nil)
end

-- g3d.cube(x, y, z, size, color, alpha?)
function g3d.cube(x, y, z, size, c, a)
  draw_world_tris(box_tris(x, y, z, size, size, size), c, a)
end

-- g3d.box(x, y, z, w, h, d, color, alpha?)
function g3d.box(x, y, z, w, h, d, c, a)
  draw_world_tris(box_tris(x, y, z, w, h, d), c, a)
end

-- g3d.sphere(x, y, z, r, color, alpha?)
function g3d.sphere(x, y, z, r, c, a)
  draw_world_tris(sphere_tris(x, y, z, r), c, a)
end

-- g3d.cylinder(x, y, z, r_top, r_bot, h, color, alpha?)
function g3d.cylinder(x, y, z, r_top, r_bot, h, c, a)
  draw_world_tris(cyl_tris(x, y, z, r_top, r_bot, h, 16), c, a)
end

-- g3d.cone(x, y, z, r, h, color, alpha?)
function g3d.cone(x, y, z, r, h, c, a)
  draw_world_tris(cyl_tris(x, y, z, 0.0, r, h, 16), c, a)
end

-- g3d.pyramid(x, y, z, w, h, color, alpha?)
-- A pyramid is raylib's 4-sided zero-top cylinder; the base radius is
-- circumscribed, so side w wants w*sqrt(2)/2.
function g3d.pyramid(x, y, z, w, h, c, a)
  draw_world_tris(cyl_tris(x, y, z, 0.0, w * 0.5 * math.sqrt(2), h, 4), c, a)
end

-- g3d.capsule(x, y, z, r, h, color, alpha?)
function g3d.capsule(x, y, z, r, h, c, a)
  draw_world_tris(capsule_tris(x, y, z, r, h), c, a)
end

-- g3d.torus(x, y, z, r, tube, color, alpha?)
function g3d.torus(x, y, z, r, tube, c, a)
  draw_world_tris(torus_tris(x, y, z, r, tube), c, a)
end

-- g3d.plane(x, y, z, w, len, color, alpha?)
function g3d.plane(x, y, z, w, len, c, a)
  draw_world_tris(plane_tris(x, y, z, w, len), c, a)
end

-- g3d.grid(slices, spacing): the raylib ground grid on XZ, uniform gray
-- (200, 200, 200) -- the engine rides raylib's DrawGrid verbatim.
-- shim approx: projected hairlines, no depth writes.
function g3d.grid(slices, spacing)
  slices = math.floor(slices or 16)
  if slices < 1 then slices = 1 end
  if slices > 64 then slices = 64 end
  refresh_camera()
  love.graphics.setColor(200 / 255, 200 / 255, 200 / 255, 1)
  local half = math.floor(slices / 2)
  for i = -half, half do
    local pts = {}
    -- line along Z at x = i*spacing
    local ax, ay, az = to_view(i * spacing, 0, -half * spacing)
    local bx, by, bz = to_view(i * spacing, 0, half * spacing)
    if az >= NEAR and bz >= NEAR then
      local sx1, sy1 = project(ax, ay, az)
      local sx2, sy2 = project(bx, by, bz)
      pts[#pts + 1] = sx1; pts[#pts + 1] = sy1; pts[#pts + 1] = sx2; pts[#pts + 1] = sy2
    end
    -- line along X at z = i*spacing
    local cx, cy, cz = to_view(-half * spacing, 0, i * spacing)
    local dx, dy, dz = to_view(half * spacing, 0, i * spacing)
    if cz >= NEAR and dz >= NEAR then
      local sx1, sy1 = project(cx, cy, cz)
      local sx2, sy2 = project(dx, dy, dz)
      pts[#pts + 1] = sx1; pts[#pts + 1] = sy1; pts[#pts + 1] = sx2; pts[#pts + 1] = sy2
    end
    if #pts >= 4 then love.graphics.line(unpack(pts)) end
  end
end

-- ---------------------------------------------------------------------------
-- Image-backed draws (the Mesh path: real view-projection + depth)
-- ---------------------------------------------------------------------------

-- Looks up a named image through the gfx domain's loader (the same love
-- Image gfx.img draws); returns the love Image or nil (missing images
-- silently skip, like the engine).
local function find_image(name)
  if load_img then
    return load_img(name)
  end
  return nil
end

-- Builds a Love transform carrying the full view-projection matrix
-- (column-vector convention, row-major setMatrix layout).
local function vp_transform()
  local P = {
    s_f / s_aspect, 0, 0, 0,
    0, s_f, 0, 0,
    0, 0, (FAR + NEAR) / (NEAR - FAR), (2 * FAR * NEAR) / (NEAR - FAR),
    0, 0, -1, 0,
  }
  local s, u, f = s_right, s_up, s_fwd
  local V = {
    s[1], s[2], s[3], -(s[1] * s_px + s[2] * s_py + s[3] * s_pz),
    u[1], u[2], u[3], -(u[1] * s_px + u[2] * s_py + u[3] * s_pz),
    -f[1], -f[2], -f[3], (f[1] * s_px + f[2] * s_py + f[3] * s_pz),
    0, 0, 0, 1,
  }
  -- VP = P * V
  local M = {}
  for row = 0, 3 do
    for col = 0, 3 do
      local sum = 0
      for k = 0, 3 do
        sum = sum + P[row * 4 + k + 1] * V[k * 4 + col + 1]
      end
      M[row * 4 + col + 1] = sum
    end
  end
  local t = love.math.newTransform()
  t:setMatrix(M[1], M[2], M[3], M[4],
    M[5], M[6], M[7], M[8],
    M[9], M[10], M[11], M[12],
    M[13], M[14], M[15], M[16])
  return t
end

-- depth helpers: enable for the Mesh path, restore for the 2D path.
-- LOVE 11.x CompareMode is "lequal" (the "lessequal" form raises
-- "Invalid comparison function").
local function depth_on()
  if love.graphics.setDepthMode then love.graphics.setDepthMode("lequal", true) end
end
local function depth_off()
  if love.graphics.setDepthMode then love.graphics.setDepthMode("always", false) end
end

-- One textured quad (mode-3D interleave via push/replaceTransform/pop).
-- corners = 4 world points, uvs = 4 (u, v) pairs, image = love Image.
local function draw_textured_quad(corners, uvs, image)
  refresh_camera()
  local fmt = {
    { "VertexPosition", "float", 3 },
    { "VertexTexCoord", "float", 2 },
  }
  local verts = {}
  for k = 1, 4 do
    verts[k] = { corners[k][1], corners[k][2], corners[k][3], uvs[k][1], uvs[k][2] }
  end
  local ok, mesh = pcall(love.graphics.newMesh, fmt, verts, "fan", "dynamic")
  if not ok or not mesh then return end
  mesh:setTexture(image)
  love.graphics.push()
  love.graphics.replaceTransform(vp_transform())
  depth_on()
  love.graphics.draw(mesh)
  depth_off()
  love.graphics.pop()
  mesh:release()
end

-- g3d.floor(image, scroll_x, scroll_y): the ground quad from (-2..2)^2 at
-- y=0; UVs offset by the scroll (REPEAT wrap tiles it). Missing image
-- silently skips, like the engine.
function g3d.floor(name, scroll_x, scroll_y)
  local image = find_image(name)
  if not image then return end
  -- REPEAT wrap so the scroll tiles (the engine sets TEXTURE_WRAP_REPEAT)
  pcall(function() image:setWrap("repeat", "repeat") end)
  local corners = {
    { -2.0, 0.0, -2.0 }, { 2.0, 0.0, -2.0 }, { 2.0, 0.0, 2.0 }, { -2.0, 0.0, 2.0 },
  }
  local uvs = {
    { 0.0 + (scroll_x or 0), 0.0 + (scroll_y or 0) },
    { 1.0 + (scroll_x or 0), 0.0 + (scroll_y or 0) },
    { 1.0 + (scroll_x or 0), 1.0 + (scroll_y or 0) },
    { 0.0 + (scroll_x or 0), 1.0 + (scroll_y or 0) },
  }
  draw_textured_quad(corners, uvs, image)
end

-- g3d.planet(image, x, y, z, r): UV sphere, 14 rings x 20 slices, textured
-- with REPEAT wrap so the u seam tiles instead of smearing.
function g3d.planet(name, x, y, z, r)
  local image = find_image(name)
  if not image then return end
  pcall(function() image:setWrap("repeat", "repeat") end)
  refresh_camera()
  local RINGS, SLICES = 14, 20
  local fmt = {
    { "VertexPosition", "float", 3 },
    { "VertexTexCoord", "float", 2 },
  }
  local verts = {}
  local function pt(i, j)
    local phi = i / RINGS * math.pi
    local th = j / SLICES * math.pi * 2
    return {
      x + r * math.sin(phi) * math.cos(th),
      y + r * math.cos(phi),
      z + r * math.sin(phi) * math.sin(th),
      th / (math.pi * 2),
      phi / math.pi,
    }
  end
  for i = 0, RINGS - 1 do
    for j = 0, SLICES - 1 do
      local quad_pts = { pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1) }
      verts[#verts + 1] = quad_pts[1]
      verts[#verts + 1] = quad_pts[2]
      verts[#verts + 1] = quad_pts[3]
      verts[#verts + 1] = quad_pts[1]
      verts[#verts + 1] = quad_pts[3]
      verts[#verts + 1] = quad_pts[4]
    end
  end
  local ok, mesh = pcall(love.graphics.newMesh, fmt, verts, "triangles", "dynamic")
  if not ok or not mesh then return end
  mesh:setTexture(image)
  love.graphics.push()
  love.graphics.replaceTransform(vp_transform())
  depth_on()
  love.graphics.draw(mesh)
  depth_off()
  love.graphics.pop()
  mesh:release()
end

-- g3d.billboard(image, x, y, z, scale?): an always-facing-camera quad at
-- the world point; size = width in world units (height follows the image
-- aspect), default 1.
function g3d.billboard(name, x, y, z, scale)
  local image = find_image(name)
  if not image then return end
  local size = scale or 1.0
  local iw, ih = image:getDimensions()
  local aspect = (ih and iw and ih > 0) and (ih / iw) or 1.0
  refresh_camera()
  -- right/up from the view basis: the quad lies in the camera plane.
  local rx, ry, rz = s_right[1] * size * 0.5, s_right[2] * size * 0.5, s_right[3] * size * 0.5
  local hh = size * aspect * 0.5
  local ux, uy, uz = s_up[1] * hh, s_up[2] * hh, s_up[3] * hh
  local corners = {
    { x - rx - ux, y - ry - uy, z - rz - uz },
    { x + rx - ux, y + ry - uy, z + rz - uz },
    { x + rx + ux, y + ry + uy, z + rz + uz },
    { x - rx + ux, y - ry + uy, z - rz + uz },
  }
  local uvs = { { 0, 0 }, { 1, 0 }, { 1, 1 }, { 0, 1 } }
  draw_textured_quad(corners, uvs, image)
end

-- g3d.extrude(pts, x, y, z, depth, color): a flat {x, z, ...} outline
-- (>= 3 pairs) extruded between y and y + depth.
function g3d.extrude(pts, x, y, z, depth, c)
  local nums = parse_nums(pts)
  if #nums < 6 or #nums % 2 ~= 0 then
    error("g3d.extrude: points must be a flat {x, z, ...} table (>= 3 pairs)", 2)
  end
  local outline = {}
  for k = 1, #nums, 2 do
    outline[#outline + 1] = { nums[k], nums[k + 1] }
  end
  draw_world_tris(extrude_tris(outline, x, y, z, depth), c, nil)
end

-- g3d.lathe(profile, x, y, z, color): a flat {radius, height, ...} profile
-- (>= 2 pairs, radius >= 0) spun around the Y axis.
function g3d.lathe(profile, x, y, z, c)
  local nums = parse_nums(profile)
  if #nums < 4 or #nums % 2 ~= 0 then
    error("g3d.lathe: profile must be a flat {radius, height, ...} table (>= 2 pairs)", 2)
  end
  local prof = {}
  for k = 1, #nums, 2 do
    local r = nums[k] < 0 and 0 or nums[k]
    prof[#prof + 1] = { r, nums[k + 1] }
  end
  draw_world_tris(lathe_tris(prof, x, y, z), c, nil)
end

-- g3d.tube(pts, r, color): a flat {x, y, z, ...} polyline swept with a
-- circle of radius r (parallel transport frames).
function g3d.tube(pts, r, c)
  local nums = parse_nums(pts)
  if #nums % 3 ~= 0 then
    error("expected a flat {x, y, z, ...} table (length divisible by 3)", 2)
  end
  local p3 = {}
  for k = 1, #nums, 3 do
    p3[#p3 + 1] = { nums[k], nums[k + 1], nums[k + 2] }
  end
  draw_world_tris(tube_tris(p3, r), c, nil)
end

-- g3d.terrain(heights, columns, spacing, color): a heightfield grid
-- (row-major heights, >= 2 full rows), raised at y = -height.
function g3d.terrain(heights, columns, spacing, c)
  local nums = parse_nums(heights)
  local cols = math.max(0, math.floor(columns or 0))
  if cols == 0 or #nums < cols * 2 then
    error("g3d.terrain: heights needs >= 2 full rows of `columns` entries", 2)
  end
  draw_world_tris(terrain_tris(nums, cols, spacing), c, nil)
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "g3d",
  install = function(S)
    S.g3d = g3d
    S.__domains.g3d = g3d
  end,
}
