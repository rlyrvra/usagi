-- === faux3 ===

-- faux3 module (wave 3) -----------------------------------------------------
-- The usagi_shapes wave-3 faux 3D: gfx.iso_box, gfx.iso_pyramid,
-- gfx.cylinder, gfx.cone (docs/0112). Solid-looking screen-space objects
-- with no camera -- the shading-from-one-color rule: the top faces lighten
-- toward white, the side faces darken toward black, all from the ONE
-- palette slot passed in.
--
-- Contract (mirrors src/core/api/gfx/faux3.rs):
-- - All draws are Draw kinds (legal inside _draw) and each face is ONE
--   love.graphics.polygon fill, so alpha < 1 never double-blends within
--   a face (faces do stack -- the engine's faces stack the same way).
-- - iso anchors: (x, y) is the screen position of the footprint's FRONT
--   corner -- the bottom corner where the two visible side faces meet.
--   The footprint spans w along the right iso axis and d along the left
--   iso axis; h rises straight up.
-- - cylinder / cone anchor (x, y) at the base ellipse's center; the body
--   rises h up.
--
-- shim approx notes are inline per function; the geometry math is a
-- faithful port (same axes, same face shades, same draw order).

-- The iso axes: 30-degree dimetric, the classic pixel-art projection.
-- ex runs right-down, ez runs left-down, ey rises up.
local COS30 = 0.8660254
local SIN30 = 0.5

-- shade(idx, light, dark, alpha): lerp the palette slot's RGB toward
-- white by `light`, then toward black by `dark`, alpha clamped 0..1.
-- Faithful port of ambient.rs shade() -- each faux3 face names its own
-- light/dark pair.
local function shade(idx, light, dark, alpha)
  local p = rgb(idx)
  local to_white = light < 0 and 0 or (light > 1 and 1 or light)
  local to_black = dark < 0 and 0 or (dark > 1 and 1 or dark)
  local r = p[1] * 255
  local g = p[2] * 255
  local b = p[3] * 255
  r = r + (255 - r) * to_white
  g = g + (255 - g) * to_white
  b = b + (255 - b) * to_white
  r = r * (1 - to_black)
  g = g * (1 - to_black)
  b = b * (1 - to_black)
  local a = alpha or 1.0
  if a < 0 then a = 0 end
  if a > 1 then a = 1 end
  love.graphics.setColor(r / 255, g / 255, b / 255, a)
end

-- One face = one filled polygon (single mesh; love triangulates
-- internally like the engine's fill_polygon earclip).
local function fill_face(pts)
  local flat = {}
  for i = 1, #pts do
    flat[#flat + 1] = pts[i][1]
    flat[#flat + 1] = pts[i][2]
  end
  love.graphics.polygon("fill", unpack(flat))
end

-- The four footprint corners of an iso shape: A = the front anchor, then
-- right (B), back (C), left (D).
local function footprint(x, y, w, d)
  local ex_x, ex_y = COS30, SIN30
  local ez_x, ez_y = -COS30, SIN30
  local a = { x, y }
  local b = { x + ex_x * w, y + ex_y * w }
  local dc = { x + ez_x * d, y + ez_y * d }
  local c = { b[1] + ez_x * d, b[2] + ez_y * d }
  return a, b, c, dc
end

-- gfx.iso_box(x, y, w, d, h, color, alpha?): an isometric block. Top
-- face light, front-left face the base color (light lift), front-right
-- face dark.
function gfx.iso_box(x, y, w, d, h, c, alpha)
  alpha = alpha or 1.0
  local a, b, cback, dcor = footprint(x, y, w, d)
  -- lift(p): straight up by h.
  local function lift(p) return { p[1], p[2] - h } end
  -- Side faces first, top last: at alpha < 1 the top must not darken
  -- over the sides it shares edges with.
  shade(c, 0.12, 0.0, alpha)
  fill_face({ a, dcor, lift(dcor), lift(a) })
  shade(c, 0.0, 0.22, alpha)
  fill_face({ a, b, lift(b), lift(a) })
  shade(c, 0.35, 0.0, alpha)
  fill_face({ lift(a), lift(b), lift(cback), lift(dcor) })
end

-- gfx.iso_pyramid(x, y, w, d, h, color, alpha?): an isometric pyramid.
-- Two back faces paint first (dark), then the two front faces (base /
-- mid) so the silhouette reads solid.
function gfx.iso_pyramid(x, y, w, d, h, c, alpha)
  alpha = alpha or 1.0
  local a, b, cback, dcor = footprint(x, y, w, d)
  -- apex = footprint centroid, raised by h.
  local apex = {
    (a[1] + b[1] + cback[1] + dcor[1]) * 0.25,
    (a[2] + b[2] + cback[2] + dcor[2]) * 0.25 - h,
  }
  -- Back faces behind the front ones, painter's order.
  shade(c, 0.0, 0.34, alpha)
  fill_face({ cback, b, apex })
  shade(c, 0.1, 0.28, alpha)
  fill_face({ cback, dcor, apex })
  shade(c, 0.18, 0.0, alpha)
  fill_face({ a, dcor, apex })
  shade(c, 0.0, 0.12, alpha)
  fill_face({ a, b, apex })
end

-- The lower half of an ellipse (angles 0..PI in the module convention:
-- 0 = +x, PI/2 = +y = down on screen) -- the visible bottom arc of a
-- base. Sampled directly (24 segs) so rx/ry stay independent.
local function lower_arc(cx, cy, rx, ry)
  local SEGS = 24
  local pts = {}
  for k = 0, SEGS do
    local ang = math.pi * k / SEGS
    pts[#pts + 1] = { cx + math.cos(ang) * rx, cy + math.sin(ang) * ry }
  end
  return pts
end

-- gfx.cylinder(x, y, rx, ry, h, color, alpha?): a can or pillar.
-- (x, y) is the base ellipse's center; the body rises h.
-- shim approx: the engine fills these faces with its own
-- fill_polygon (earclip); love.graphics.polygon triangulates
-- internally -- same single-mesh contract, same coverage.
function gfx.cylinder(x, y, rx, ry, h, c, alpha)
  alpha = alpha or 1.0
  if rx <= 0 or ry <= 0 then return end
  -- Side band: lower base arc up to the same arc at y-h, one mesh.
  local bottom = lower_arc(x, y, rx, ry)
  local top = lower_arc(x, y - h, rx, ry)
  -- reverse the top arc so the band walks one closed loop
  local band = {}
  for i = 1, #bottom do band[#band + 1] = bottom[i] end
  for i = #top, 1, -1 do band[#band + 1] = top[i] end
  shade(c, 0.0, 0.12, alpha)
  fill_face(band)
  -- Top cap: full ellipse, light. Segment count mirrors the engine's
  -- ellipse_points: 48 segments, doubled when the radius runs big.
  shade(c, 0.35, 0.0, alpha)
  local segs = 48
  if rx > 64 or ry > 64 then segs = 96 end
  local cap = {}
  for k = 0, segs do
    local ang = math.pi * 2 * k / segs
    cap[#cap + 1] = { x + math.cos(ang) * rx, (y - h) + math.sin(ang) * ry }
  end
  fill_face(cap)
end

-- gfx.cone(x, y, rx, ry, h, color, alpha?): (x, y) is the base ellipse's
-- center; the apex sits h straight above it.
function gfx.cone(x, y, rx, ry, h, c, alpha)
  alpha = alpha or 1.0
  if rx <= 0 or ry <= 0 then return end
  -- Base: lower half ellipse in the darkest shade (the ground-side rim).
  shade(c, 0.0, 0.38, alpha)
  fill_face(lower_arc(x, y, rx, ry))
  -- Body: apex + the full lower arc swept back along the rim, one mesh.
  local body = { { x, y - h } }
  local arc = lower_arc(x, y, rx, ry)
  for i = #arc, 1, -1 do body[#body + 1] = arc[i] end
  shade(c, 0.15, 0.0, alpha)
  fill_face(body)
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "faux3",
  install = function(S)
    S.gfx = gfx
    S.__domains.faux3 = S.gfx
  end,
}
