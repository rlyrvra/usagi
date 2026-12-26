-- === ambient ===

-- ambient domain (docs/0112, usagi_shapes wave 2) ----------------------------
-- The clock ambients, ported from src/core/api/gfx/ambient.rs: `beam`,
-- `aura`, `fire`, `smoke`, `water` in world space; `rain`, `snow`,
-- `starfield` full-screen over the game resolution. Every function is one
-- call, one complete result -- no emitter objects, no cleanup, no seeds.
--
-- The design rule these honor: **deterministic, engine-owned motion.**
-- There is NO RNG anywhere -- every animation is a pure function of the
-- clock plus a per-element constant phase, and the weather/star fields
-- place their elements from an integer hash (ambient.rs hash01, ported
-- exactly with arithmetic -- % and floor on powers of two are exact for
-- integers below 2^53, so the wrapping multiply and the rotate need no
-- bitops). Two sessions at the same elapsed time render the same frame
-- and a live reload cannot jump.
--
-- The functions merge into the SHARED `gfx` table (the engine registers
-- them on the same Lua surface), so this domain must pack AFTER gfx (see
-- the wiring note at the bottom and in core.lua).

gfx = gfx or {}

-- === the ambient clock ===

local amb_now = 0

-- Registry-global tick (docs/0114 registry contract): core.lua's
-- love.update must call ambient_tick(dt) every frame with the same raw
-- capped dt it gives fx_tick. A module clock (advanced by the wiring) is
-- preferred over love.timer.getTime() so hitstop / slow-mo can freeze it
-- later by passing scaled dt, matching the engine's own clock semantics.
function ambient_tick(dt)
  amb_now = amb_now + (dt or 0)
end

-- === shared helpers ===

local TAU = math.pi * 2

-- Deterministic 0..1 hash of an integer (ambient.rs hash01, exact):
-- x = (i * 2654435761) wrapping u32, rotate_right(9), low 16 bits scaled.
-- rotate_right(9) = (x >> 9) | (x << 23) -- the two pieces are disjoint
-- (top 9 bits zero vs low 9 bits zero), so addition is the or.
local function hash01(i)
  local x = (i * 2654435761) % 4294967296
  x = math.floor(x / 512) + (x % 512) * 8388608  -- 2^23
  return (x % 65536) / 65535
end

-- Lerp a palette slot toward white (`light`) then toward black (`dark`),
-- alpha clamped 0..1, and set it (ambient.rs shade). shim approx: the
-- engine mixes in 0..255 u8 steps, the shim mixes the 0..1 float palette
-- the registry carries -- same rule, rounding differs by at most a step.
local function shade_set(idx, light, dark, alpha)
  local p = rgb(idx)
  local tw = light
  if tw < 0 then tw = 0 elseif tw > 1 then tw = 1 end
  local tb = dark
  if tb < 0 then tb = 0 elseif tb > 1 then tb = 1 end
  local r, g, b = p[1], p[2], p[3]
  r = r + (1 - r) * tw
  g = g + (1 - g) * tw
  b = b + (1 - b) * tw
  r = r * (1 - tb)
  g = g * (1 - tb)
  b = b * (1 - tb)
  local a = alpha
  if a < 0 then a = 0 elseif a > 1 then a = 1 end
  love.graphics.setColor(r, g, b, a)
end

-- Span-filled annulus between r_in and r_out around a snapped center, one
-- row rectangle per scanline (the gfx.circ_ex technique) with a pre-set
-- RGBA. Stands in for raylib's DrawRing (a 40-segment polygon annulus).
local function annulus(cx, cy, r_out, r_in)
  if r_out <= 0 then return end
  if r_in < 0 then r_in = 0 end
  cx, cy = snap(cx), snap(cy)
  local ro = math.floor(r_out + 0.5)
  local ri = math.floor(r_in + 0.5)
  if ro < 1 then return end
  for dy = -ro, ro do
    local xo = math.floor(math.sqrt(ro * ro - dy * dy) + 0.5)
    if ri > 0 and math.abs(dy) <= ri then
      local xi = math.floor(math.sqrt(ri * ri - dy * dy) + 0.5)
      if xo > xi then
        love.graphics.rectangle("fill", cx - xo, cy + dy, xo - xi + 1, 1)
        love.graphics.rectangle("fill", cx + xi, cy + dy, xo - xi + 1, 1)
      end
    else
      love.graphics.rectangle("fill", cx - xo, cy + dy, 2 * xo + 1, 1)
    end
  end
end

-- === effect-adjacent ambients (clock-driven, world space) ===

-- gfx.beam(x1, y1, x2, y2, width, color, alpha?): a pulsing laser -- a
-- wide soft body under a bright hot core, both pulsing from the clock
-- (pulse = 0.7 + 0.3 * sin(t * 18)).
function gfx.beam(x1, y1, x2, y2, width, color, alpha)
  local base = alpha or 1
  local pulse = 0.7 + 0.3 * math.sin(amb_now * 18)
  if width > 0 then
    gfx.line_ex(x1, y1, x2, y2, width, color, base * 0.4 * pulse)
    gfx.line_ex(x1, y1, x2, y2, math.max(width * 0.35, 1), color,
                base * pulse)
  end
end

-- gfx.aura(x, y, radius, color, alpha?): orbiting energy -- a faint core
-- disc and ring plus six orbs circling on clock-driven phases (ambient.rs
-- aura, the phase math verbatim).
function gfx.aura(x, y, radius, color, alpha)
  local base = alpha or 1
  if radius <= 0 then return end
  -- Faint core + ring (both at 30% alpha), then the orbiting orbs.
  gfx.circ_fill(x, y, radius * 0.35, color, base * 0.3)
  set_color(color, base * 0.3)
  annulus(x, y, radius, radius * 0.92)
  for i = 0, 5 do
    local ang = amb_now * 1.8 + i * TAU / 6
    local r = radius * (0.85 + 0.15 * math.sin(amb_now * 2.3 + i))
    local px = x + math.cos(ang) * r
    local py = y + math.sin(ang) * r
    local orb_r = 2.5 + 1.5 * math.abs(math.sin(amb_now * 3.0 + i))
    gfx.circ_fill(px, py, orb_r, color, base * 0.9)
  end
end

-- gfx.fire(x, y, w, h, alpha?): living flames -- three layered blob bands
-- (layer 0 = red base slot 9, 1 = orange body slot 10, 2 = yellow core
-- slot 11) cycling bottom-up inside the w x h box; (x, y) is the top-left.
-- Each blob's phase is constant, so the flame is a pure clock function.
-- shim approx: blobs draw at float centers through love's circle fill
-- (the engine's DrawCircleV rasterizes its own spans).
function gfx.fire(x, y, w, h, alpha)
  local base = alpha or 1
  if w <= 0 or h <= 0 then return end
  for layer = 0, 2 do
    local idx, layer_a, shrink
    if layer == 0 then
      idx, layer_a, shrink = 9, 0.45, 0
    elseif layer == 1 then
      idx, layer_a, shrink = 10, 0.6, 0.22
    else
      idx, layer_a, shrink = 11, 0.75, 0.4
    end
    set_color(idx, layer_a * base)
    for i = 0, 5 do
      local phase = amb_now * 2 + i * 1.7 + layer * 2.3
      local p = phase % 1
      local yy = y + h - p * h * (1 - shrink * 0.35)
      local xx = x + w * (i + 0.5) / 6
             + math.sin(phase * 3 + i * 2.1) * w * 0.06
      local r = (w / 6) * (0.9 - 0.45 * p) * (1 - shrink)
      if r > 0.5 then
        love.graphics.circle("fill", xx, yy, r)
      end
    end
  end
end

-- gfx.smoke(x, y, size, alpha?): a rising plume -- seven puffs that grow
-- and fade on the clock (ambient.rs smoke, the phase math verbatim).
function gfx.smoke(x, y, size, alpha)
  local base = alpha or 1
  if size <= 0 then return end
  for i = 0, 6 do
    local phase = amb_now * 0.9 + i * 0.37
    local p = phase % 1
    local yy = y - p * size
    local xx = x + math.sin(phase * 2.2 + i * 2.6) * size * 0.18
    local r = size * 0.16 * (0.4 + p * 0.9)
    if r > 0.5 then
      shade_set(6, 0, 0, (1 - p) * 0.5 * base)
      love.graphics.circle("fill", xx, yy, r)
    end
  end
end

-- gfx.water(x, y, w, h, color, alpha?): a rippling surface -- a sine wave
-- (surf = y + sin(gx * 0.08 + t * 2.4) * 1.6) over a translucent body
-- filled as ONE mesh, plus four bright dashes drifting under the surface
-- (ambient.rs water, the phase math verbatim). shim approx: the shaded
-- body/glint colors set raw RGB (the registry's set_color only takes
-- slots); glint dashes draw as thickness-1.5 quads, the gfx.line_ex
-- technique, matching the engine's draw_line_ex.
function gfx.water(x, y, w, h, color, alpha)
  local base = alpha or 1
  if w <= 0 or h <= 0 then return end
  local function surf(gx)
    return y + math.sin(gx * 0.08 + amb_now * 2.4) * 1.6
  end
  -- Body: 21 surface samples down to the flat floor, one polygon.
  local body = {}
  local steps = 20
  for k = 0, steps do
    local gx = x + w * k / steps
    body[#body + 1] = gx
    body[#body + 1] = surf(gx)
  end
  body[#body + 1] = x + w
  body[#body + 1] = y + h
  body[#body + 1] = x
  body[#body + 1] = y + h
  shade_set(color, 0, 0.1, 0.6 * base)
  love.graphics.polygon("fill", unpack(body))
  -- Glints: four bright dashes drifting under the surface.
  for i = 0, 3 do
    local gx = x + ((amb_now * 0.13 + i * 0.29) % 1) * w
    local gy = surf(gx) + 3 + (i % 2) * 4
    shade_set(color, 0.55, 0, 0.6 * base)
    love.graphics.polygon("fill",
      gx, gy - 0.75, gx + 5, gy - 0.75,
      gx + 5, gy + 0.75, gx, gy + 0.75)
  end
end

-- === full-screen weather + starfield (screen space over the game res) ===

-- gfx.rain(amount): slanted streaks falling down-left, wrapping the game
-- resolution (ambient.rs draw_rain; amount clamps 1..220). 1px lines
-- through gfx.line, the shim's exact draw_line stand-in.
-- shim approx: the engine takes u32 (negative amounts error there); the
-- shim clamps them into range instead.
function gfx.rain(amount)
  local w, h = usagi.GAME_W, usagi.GAME_H
  if w <= 0 or h <= 0 then return end
  local n = math.floor(amount or 0)
  if n < 1 then n = 1 elseif n > 220 then n = 220 end
  for i = 0, n - 1 do
    local h1 = hash01(i * 2 + 1)
    local h2 = hash01(i * 2)
    local speed = 150 + h2 * 110
    local x0 = (h1 * w - amb_now * 34) % w
    local y0 = (h2 * h + amb_now * speed) % h
    gfx.line(x0, y0, x0 + 2, y0 + 9, 7, 0.55)  -- light gray streaks
  end
end

-- gfx.snow(amount): drifting flakes with a per-flake sine sway, wrapping
-- the game resolution (ambient.rs draw_snow; amount clamps 1..160). Big
-- flakes (r 2) for hash03 > 0.72, white at 0.85 alpha, span-filled discs
-- through gfx.circ_fill.
function gfx.snow(amount)
  local w, h = usagi.GAME_W, usagi.GAME_H
  if w <= 0 or h <= 0 then return end
  local n = math.floor(amount or 0)
  if n < 1 then n = 1 elseif n > 160 then n = 160 end
  for i = 0, n - 1 do
    local h1 = hash01(i * 3 + 1)
    local h2 = hash01(i * 3 + 2)
    local h3 = hash01(i * 3)
    local fall = 24 + h3 * 34
    local x = (h1 * w + math.sin(amb_now * 0.9 + i) * 16 + amb_now * 10) % w
    local y = (h2 * h + amb_now * fall) % h
    local r = h3 > 0.72 and 2 or 1
    gfx.circ_fill(x, y, r, 8, 0.85)  -- white flakes
  end
end

-- gfx.starfield(speed): three parallax layers scrolling left, brighter and
-- sparser in front (ambient.rs draw_starfield). Layer stars: counts
-- 26/17/8, depths 0.35/0.85/1.35, alphas 0.4/0.7/1.0, sizes 1/2/2, all
-- hashed from the same deterministic hash01; stars keep off the very
-- bottom row (y spans 96% of the height). Negative speed scrolls right.
function gfx.starfield(speed)
  local w, h = usagi.GAME_W, usagi.GAME_H
  if w <= 0 or h <= 0 then return end
  for layer = 0, 2 do
    local count = 26 - layer * 9
    local depth = 0.35 + layer * 0.5
    local alpha = 0.4 + layer * 0.3
    local size = (layer == 0) and 1 or 2
    for i = 0, count - 1 do
      local h1 = hash01((layer + 1) * 67 + i * 2 + 1)
      local h2 = hash01((layer + 1) * 67 + i * 2)
      local x = (h1 * w + amb_now * speed * depth) % w
      local y = h2 * h * 0.96
      gfx.rect_fill(x, y, size, size, 8, alpha)  -- white stars
    end
  end
end

-- === core wiring (the lines core.lua must add; docs/0114 registry style) ===
-- 1. PACKED_ORDER: insert "fx" and "ambient" right after "gfx" (both merge
--    into the gfx table and call its helpers, so gfx must load first):
--      local PACKED_ORDER = { "gfx", "fx", "ambient", "input", ... }
-- 2. Pre-seeded frame state (next to `effect_tick = function(_dt) end`):
--      fx_tick = function(_dt) end
--      ambient_tick = function(_dt) end
--      fx_render_seam = function() end
-- 3. love.update, right after `effect_tick(dt)`:
--      fx_tick(dt)
--      ambient_tick(dt)
-- 4. love.draw, right after the `if type(_G._draw) == "function" then
--    _G._draw(...) end` block and BEFORE the `love.graphics.setShader()`
--    DrawScope-drop mirror (the engine renders fx inside the frame's draw
--    scope, camera live, before the flash/transition overlays):
--      fx_render_seam()
--    (fx.render_seam draws the Fire store + trails; ambient has no store
--    and needs no draw-tail hook -- its calls are stateless Draw kinds.)

-- Domain registration (docs/0114): install(S) attaches the export and
-- marks the domain as packed. ambient merges into the shared gfx table
-- (the engine registers these on the same Lua surface), so
-- __domains.ambient points at the same table.
return {
  name = "ambient",
  install = function(S)
    S.gfx = gfx
    S.__domains.ambient = S.gfx
  end,
}
