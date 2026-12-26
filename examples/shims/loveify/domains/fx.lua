-- === fx ===

-- fx domain (docs/0112, the usagi_shapes effect core) ------------------------
-- Port of src/core/api/gfx/fx.rs: the three call kinds behind the shapes'
-- juice layer. The functions merge into the SHARED `gfx` table (the engine
-- registers them on the same Lua surface: gfx.glow, gfx.burst, gfx.trail,
-- ...), so this domain must pack AFTER gfx (see the wiring note at the
-- bottom and in core.lua).
--
--   Draw   -- gfx.glow / gfx.ribbon / gfx.bolt: stateless, drawn where
--             called, animated from the fx clock (fx_tick below is the
--             shim stand-in for the engine's elapsed clock).
--   Fire   -- gfx.burst / gfx.shockwave / gfx.slash / gfx.popup /
--             gfx.explosion / gfx.shatter: one call spawns the whole
--             effect into a capped store (cap 256, oldest dropped); the
--             store plays out on the fx clock and is rendered by the
--             draw-tail seam (fx.render_seam / fx_render_seam).
--   Fire lifetimes (engine-clock seconds, from fx.rs):
--             burst per-spark 0.35..0.65, shockwave 0.4, slash 0.2,
--             popup 1.1, explosion flash 0.14, shatter 1.0.
--   Follow -- gfx.trail(id, x, y, width, color): remembers the newest 32
--             points per id, ages them out at 0.35s, fades when the calls
--             stop. Id = number or string (number and string ids key
--             disjoint trails).
--
-- Determinism: spawn-time randomness comes from a store-local xorshift64*
-- (fx.rs next_f32) seeded from the fx clock, so a given spawn order always
-- produces the same sparks. Positions integrate CLOSED-FORM at render time
-- from precomputed launch state (angle/speed/life) -- a spawn is O(count)
-- work and the render never steps a simulation forward.
--
-- shim approx (RNG transport): the engine seeds its xorshift from the f64
-- BIT PATTERN of the clock and mixes bolt seeds from f64 bit patterns of
-- coordinates. The LuaJIT Lua dialect has no bitwise operators (and the
-- shim deliberately avoids the bit.* library -- see domains/rng.lua), so
-- the state is kept as two 32-bit limbs and every shift/xor/multiply is
-- done with exact integer arithmetic (% and floor on powers of two are
-- exact for integers below 2^53). Same contract -- deterministic per
-- session and per spawn order -- not the same byte stream as the engine.

gfx = gfx or {}

-- === the fx clock ===

local fx_now = 0

-- Registry-global tick (docs/0114 registry contract): core.lua's
-- love.update must call fx_tick(dt) every frame, right after
-- effect_tick(dt), with the same raw capped dt. Fire lifetimes and the
-- Draw kinds then animate on the real clock and keep playing through
-- hitstop / slow-mo, exactly like the engine's elapsed clock (frame.rs
-- advances elapsed before the hitstop gate).
function fx_tick(dt)
  fx_now = fx_now + (dt or 0)
end

-- === constants (verbatim from fx.rs) ===

local TAU = math.pi * 2
local MAX_FIRE = 256        -- live Fire cap; past this the oldest drops
local BURST_DEFAULT = 18    -- spark count default
local BURST_MAX = 48        -- spark count ceiling
local TRAIL_POINTS = 32     -- points kept per trail id
local TRAIL_LIFE = 0.35     -- seconds a trail point survives
local SHOCKWAVE_LIFE = 0.4
local SLASH_LIFE = 0.2
local POPUP_LIFE = 1.1
local FLASH_LIFE = 0.14     -- explosion's white disc
local SHATTER_LIFE = 1.0
local SHATTER_GRAVITY = 340 -- px/s^2, straight down
local F32_EPS = 1.1920929e-7  -- f32::EPSILON, the engine's degenerate guards
local POW2_32 = 4294967296

-- === store-local xorshift64* (fx.rs next_f32, exact port) ===

-- 32-bit xor via a 16x16 nibble table (no bitops in the LuaJIT dialect).
local XOR_NIB = {}
for a = 0, 15 do
  for b = 0, 15 do
    local r, sa, sb, scale = 0, a, b, 1
    for _ = 1, 4 do
      if sa % 2 ~= sb % 2 then r = r + scale end
      sa = math.floor(sa / 2)
      sb = math.floor(sb / 2)
      scale = scale * 2
    end
    XOR_NIB[a * 16 + b] = r
  end
end

-- a xor b for 32-bit limbs (a, b integers 0..2^32-1), 8 nibbles each.
local function xor32(a, b)
  local r, scale = 0, 1
  for _ = 1, 8 do
    r = r + XOR_NIB[(a % 16) * 16 + (b % 16)] * scale
    a = math.floor(a / 16)
    b = math.floor(b / 16)
    scale = scale * 16
  end
  return r
end

-- 32-bit logical shift right (exact: limb < 2^32).
local function shr32(a, s)
  return math.floor(a / 2 ^ s)
end

-- 32-bit shift left mod 2^32 (exact: (a mod 2^(32-s)) * 2^s < 2^32).
local function shl32(a, s)
  return (a % 2 ^ (32 - s)) * 2 ^ s
end

-- One xorshift64* round: x ^= x >> 12; x ^= x << 25; x ^= x >> 27, on the
-- hi/lo 32-bit limbs of the 64-bit state. Nonzero states stay nonzero.
local function xs_shift(hi, lo)
  -- x ^= x >> 12 (lo picks up hi's spilled bits; the pieces are disjoint)
  lo = xor32(lo, (shr32(lo, 12) + shl32(hi, 20)) % POW2_32)
  hi = xor32(hi, shr32(hi, 12))
  -- x ^= x << 25
  local nlo = xor32(lo, shl32(lo, 25))
  local nhi = xor32(hi, (shl32(hi, 25) + shr32(lo, 7)) % POW2_32)
  lo, hi = nlo, nhi
  -- x ^= x >> 27
  nlo = xor32(lo, (shr32(lo, 27) + shl32(hi, 5)) % POW2_32)
  nhi = xor32(hi, shr32(hi, 27))
  return nhi, nlo
end

-- The xorshift64* output step: v = x * 0x2545F4914F6CDD1D (mod 2^64),
-- top 24 bits -> 0..1. The 64-bit multiply runs in 16-bit limbs (each
-- partial product < 2^32, exact); v >> 40 = r3 * 2^8 + r2 >> 8.
local MULT_LIMB = { 0xDD1D, 0x4F6C, 0xF491, 0x2545 }
local function xs_out(hi, lo)
  local xl = { lo % 65536, math.floor(lo / 65536),
               hi % 65536, math.floor(hi / 65536) }
  local r = { 0, 0, 0, 0 }
  for j = 1, 4 do
    local acc = r[j]
    for i = 1, j do
      acc = acc + xl[i] * MULT_LIMB[j - i + 1]
    end
    r[j] = acc % 65536
    if j < 4 then r[j + 1] = math.floor(acc / 65536) end
  end
  return (r[4] * 256 + math.floor(r[3] / 256)) / 16777216
end

-- The store's rng state (fx.rs FxStore.rng as hi/lo limbs).
local rng_hi, rng_lo = 0, 0
local rng_seeded = false

-- Seed from the fx clock at the first draw (fx.rs seeds from the first
-- clock read; the engine mixes the f64 bit pattern, the shim mixes the
-- value arithmetically -- same determinism contract). Odd state forced
-- (the engine's `| 1`), zero state never survives.
local function ensure_rng_seed()
  if rng_seeded then return end
  rng_seeded = true
  local t = fx_now
  local hi = math.floor(t) % POW2_32
  local lo = math.floor((t * POW2_32) % POW2_32)
  if hi == 0 and lo == 0 then lo = 1 end
  if lo % 2 == 0 then lo = lo + 1 end
  rng_hi, rng_lo = hi, lo
end

-- One uniform 0..1 roll, advancing the store state (fx.rs next_f32).
local function next_rand()
  ensure_rng_seed()
  rng_hi, rng_lo = xs_shift(rng_hi, rng_lo)
  return xs_out(rng_hi, rng_lo)
end

-- === the store: Fire list + Follow map ===

local fire = {}    -- live Fire effects, spawn order (the engine's Vec)
local trails = {}  -- id key -> { points = {{t,x,y}...oldest first}, width, color }

-- Push with the oldest-dropped cap (fx.rs push_fire).
local function push_fire(fx)
  if #fire >= MAX_FIRE then
    table.remove(fire, 1)
  end
  fire[#fire + 1] = fx
end

-- Drops expired Fire effects and stale trail points. Runs at the top of
-- the render seam (fx.rs prune); an empty store never gets here.
local function prune(now)
  local keep, n = {}, 0
  for i = 1, #fire do
    local fx = fire[i]
    -- fx.rs retain rule: now - born <= life stays (life is the max spark
    -- life for a burst, computed at spawn below).
    if now - fx.born <= fx.life then
      n = n + 1
      keep[n] = fx
    end
  end
  fire = keep
  for key, t in pairs(trails) do
    local pts = t.points
    local drop = 0
    while pts[drop + 1] and now - pts[drop + 1][1] > TRAIL_LIFE do
      drop = drop + 1
    end
    if drop > 0 then
      for j = drop + 1, #pts do pts[j - drop] = pts[j] end
      for j = #pts - drop + 1, #pts do pts[j] = nil end
    end
    if #pts == 0 then trails[key] = nil end
  end
end

-- === Fire: the spawn surface (legal anywhere; nothing draws here) ===

-- Shared burst spawn (fx.rs FxStore::burst): count clamps 1..48, three
-- rolls per spark in the engine's order (angle, speed, life).
local function spawn_burst(x, y, color, count)
  local n = count or BURST_DEFAULT
  if n < 1 then n = 1 elseif n > BURST_MAX then n = BURST_MAX end
  -- shim approx: the engine takes u32 (a fractional count errors there);
  -- the shim floors instead.
  n = math.floor(n)
  local born = fx_now
  local sparks = {}
  local life_max = 0
  for _ = 1, n do
    -- Engine roll order per spark: angle, then speed, then life.
    local angle = next_rand() * TAU
    local speed = 40 + next_rand() * 110  -- speeds spread wide: 40..150 px/s
    local life = 0.35 + next_rand() * 0.3
    if life > life_max then life_max = life end
    sparks[#sparks + 1] = { angle = angle, speed = speed, life = life }
  end
  push_fire({ kind = "burst", x = x, y = y, color = color,
              born = born, life = life_max, sparks = sparks })
end

-- gfx.burst(x, y, color, count?): sparks fly out, slow down and fade.
function gfx.burst(x, y, color, count)
  spawn_burst(x, y, color, count)
end

-- gfx.shockwave(x, y, radius, color): an expanding ring that thins out.
function gfx.shockwave(x, y, radius, color)
  if radius > 0 then
    push_fire({ kind = "shockwave", x = x, y = y, radius = radius,
                color = color, born = fx_now, life = SHOCKWAVE_LIFE })
  end
end

-- gfx.slash(x, y, radius, a0, a1, color): a sword swipe through its sweep.
function gfx.slash(x, y, radius, a0, a1, color)
  if radius > 0 and a1 > a0 then
    push_fire({ kind = "slash", x = x, y = y, radius = radius,
                a0 = a0, a1 = a1, color = color,
                born = fx_now, life = SLASH_LIFE })
  end
end

-- gfx.popup(text, x, y, color): a damage number that hops up and fades.
function gfx.popup(text, x, y, color)
  push_fire({ kind = "popup", text = tostring(text), x = x, y = y,
              color = color, born = fx_now, life = POPUP_LIFE })
end

-- gfx.explosion(x, y, size): the composite -- orange sparks (slot 10),
-- gray debris (slot 6), a red shockwave ring (slot 9) and a fast white
-- flash. Four pushes from one call, `size` (6..80 px) scales it all
-- (fx.rs FxStore::explosion, counts floor'd like the engine's `as u32`).
function gfx.explosion(x, y, size)
  if size < 6 then size = 6 elseif size > 80 then size = 80 end
  local born = fx_now
  spawn_burst(x, y, 10, math.floor(size / 3 + 10))
  spawn_burst(x, y, 6, math.floor(size / 8 + 4))
  if size > 0 then
    push_fire({ kind = "shockwave", x = x, y = y, radius = size * 1.5,
                color = 9, born = born, life = SHOCKWAVE_LIFE })
    push_fire({ kind = "flash", x = x, y = y, radius = size * 0.55,
                born = born, life = FLASH_LIFE })
  end
end

-- gfx.shatter(name, x, y): the image breaks into a 2..5 x 2..5 grid of
-- shards launched outward from its center (fx.rs FxStore::shatter). (x, y)
-- is the image's top-left, the same anchor as gfx.img; missing image
-- spawns nothing. Launch state precomputes here; the shard Quads cut the
-- texture once so the render pass does no per-frame allocation.
function gfx.shatter(name, x, y)
  -- load_img is the gfx domain's image cache (registry slot); without the
  -- gfx domain there is nothing to shatter.
  local img = type(load_img) == "function" and load_img(name) or nil
  if not img then return end
  local tw, th = img:getDimensions()
  if tw <= 0 or th <= 0 then return end
  local cols = math.floor(tw / 14)
  local rows = math.floor(th / 14)
  if cols < 2 then cols = 2 elseif cols > 5 then cols = 5 end
  if rows < 2 then rows = 2 elseif rows > 5 then rows = 5 end
  local cw = tw / cols
  local ch = th / rows
  local born = fx_now
  local shards = {}
  for r = 0, rows - 1 do
    for c = 0, cols - 1 do
      -- Shard center relative to the image center sets the launch
      -- direction; vy carries the upward bias (-70 px/s).
      local cx = (c + 0.5) * cw - tw / 2
      local cy = (r + 0.5) * ch - th / 2
      local speed = 50 + next_rand() * 80
      local angle = math.atan2(cy, cx)
      local q = love.graphics.newQuad(c * cw, r * ch, cw, ch, tw, th)
      shards[#shards + 1] = {
        sx = c * cw, sy = r * ch, sw = cw, sh = ch,
        dx = cx, dy = cy,
        vx = math.cos(angle) * speed,
        vy = math.sin(angle) * speed - 70,
        spin = (next_rand() - 0.5) * 12,
        quad = q,
      }
    end
  end
  push_fire({ kind = "shatter", name = name,
              x = x + tw / 2, y = y + th / 2,
              born = born, life = SHATTER_LIFE, shards = shards })
end

-- === Follow: gfx.trail(id, x, y, width, color) ===

-- Appends the position for `id`, keeping the newest TRAIL_POINTS, with the
-- engine's same-point spam guard (within a 1/240s window and < 0.01px of
-- movement the call is a no-op). Width/color come from the latest call.
function gfx.trail(id, x, y, width, color)
  if type(id) ~= "number" and type(id) ~= "string" then
    error("gfx.trail: id must be a number or string (it keys the remembered positions)", 2)
  end
  -- shim approx: the engine keys Num(u64)/Str(String); number ids key via
  -- their absolute decimal form here (the engine's negative-integer ids
  -- also abs), so "1" the string and 1 the number stay disjoint.
  local key = type(id) == "number" and ("n" .. tostring(math.abs(id)))
              or ("s" .. id)
  local t = trails[key]
  if not t then
    t = { points = {}, width = 0, color = nil }
    trails[key] = t
  end
  t.width = width or 0
  t.color = color
  local back = t.points[#t.points]
  if back and fx_now - back[1] < 1 / 240
      and (math.abs(back[2] - x) + math.abs(back[3] - y)) < 0.01 then
    return -- same-point spam within a frame window: no growth
  end
  t.points[#t.points + 1] = { fx_now, x, y }
  while #t.points > TRAIL_POINTS do
    table.remove(t.points, 1)
  end
end

-- === Draw: the stateless surface (legal inside _draw only) ===

-- gfx.glow(x, y, radius, color, alpha?): soft light -- four concentric
-- discs, alpha falling off quadratically (fx.rs draw_glow, STEPS = 4).
-- shim approx: the discs snap to whole pixels through gfx.circ_fill
-- (the engine rounds the center and keeps the float radius per disc).
function gfx.glow(x, y, radius, color, alpha)
  if radius <= 0 then return end
  local base = alpha or 1
  for i = 0, 3 do
    local f = 1 - i / 4
    gfx.circ_fill(x, y, radius * f, color, base * f * f)
  end
end

-- Tapered band along a polyline (fx.rs tapered_band): per-vertex width
-- interpolated from w0 to w1, normals averaged across adjacent segments
-- (ends fall back to their single segment's normal). One closed polygon,
-- so alpha < 1 never blends the band over itself (the single-mesh rule).
local function tapered_band(pts, w0, w1)
  local n = #pts / 2
  if n < 2 then return nil end
  local left, right = {}, {}
  for i = 1, n do
    -- Adjacent-segment normal (engine's saturating_sub / min rule).
    local pi = (i > 1) and (i - 1) or i
    local ni = (i < n) and (i + 1) or n
    local dx = pts[ni * 2 - 1] - pts[pi * 2 - 1]
    local dy = pts[ni * 2] - pts[pi * 2]
    local len = math.sqrt(dx * dx + dy * dy)
    local nx, ny = 0, 0
    if len > F32_EPS then
      nx, ny = -dy / len, dx / len
    end
    local f = (i - 1) / (n - 1)
    local half = (w0 + (w1 - w0) * f) / 2
    local x, y = pts[i * 2 - 1], pts[i * 2]
    left[#left + 1] = x + nx * half
    left[#left + 1] = y + ny * half
    right[#right + 1] = x - nx * half
    right[#right + 1] = y - ny * half
  end
  for i = #right, 1, -2 do
    left[#left + 1] = right[i - 1]
    left[#left + 1] = right[i]
  end
  return left
end

-- gfx.ribbon(points, w0, w1, color, alpha?): a tapering band along a
-- polyline {x1, y1, x2, y2, ...}: tentacles, slashes, streamers.
function gfx.ribbon(points, w0, w1, color, alpha)
  if type(points) ~= "table" then return end
  if #points < 4 or (w0 <= 0 and w1 <= 0) then return end
  -- shim approx: the engine's parse_points ignores a trailing unpaired
  -- value; floor(#points / 2) reads as many pairs as fit.
  local band = tapered_band(points, w0, w1)
  if not band then return end
  set_color(color, alpha)
  love.graphics.polygon("fill", unpack(band))
end

-- Midpoint-displacement lightning (fx.rs bolt_points): five refinement
-- rounds, jitter scaled by 0.55 per round, rolls from the caller's seed so
-- spawn-time bolts are deterministic and per-frame flicker is stable.
-- Returns the flat point list and the advanced seed.
local function bolt_points(x1, y1, x2, y2, jitter, hi, lo)
  local pts = { x1, y1, x2, y2 }
  local amp = jitter
  for _ = 1, 5 do
    local out = {}
    local m = #pts / 2
    for k = 1, m - 1 do
      local ax, ay = pts[k * 2 - 1], pts[k * 2]
      local bx, by = pts[k * 2 + 1], pts[k * 2 + 2]
      out[#out + 1] = ax
      out[#out + 1] = ay
      local dx, dy = bx - ax, by - ay
      local len = math.sqrt(dx * dx + dy * dy)
      if len > F32_EPS then
        local nx, ny = -dy / len, dx / len
        hi, lo = xs_shift(hi, lo)
        local r = xs_out(hi, lo) * 2 - 1
        out[#out + 1] = (ax + bx) / 2 + nx * r * amp
        out[#out + 1] = (ay + by) / 2 + ny * r * amp
      end
    end
    out[#out + 1] = pts[#pts - 1]
    out[#out + 1] = pts[#pts]
    pts = out
    amp = amp * 0.55
  end
  return pts, hi, lo
end

-- gfx.bolt's flicker seed (fx.rs mixes (now*15).to_bits() with the f64 bit
-- patterns of the endpoints, rotate_left 16/32/48). shim approx: the mix
-- runs on arithmetic limbs instead -- the 15Hz bucket (the documented
-- re-roll rate) plus quantized endpoints keep two bolts from ever sharing
-- a shape; all products stay below 2^53 so the arithmetic is exact.
local function bolt_seed(x1, y1, x2, y2)
  local bucket = math.floor(fx_now * 15) % 65536
  local lo = (bucket * 2654435761
    + (math.floor(x1 * 4) % 65536) * 668265263
    + (math.floor(y1 * 4) % 65536) * 374761393) % POW2_32
  local hi = ((math.floor(x2 * 4) % 65536) * 2246822519
    + (math.floor(y2 * 4) % 65536) * 3266489917
    + bucket * 40503) % POW2_32
  if hi == 0 and lo == 0 then lo = 1 end
  if lo % 2 == 0 then lo = lo + 1 end
  return hi, lo
end

-- Draw one polyline's window pairs as 1px lines (fx.rs's draw_line loop).
local function draw_bolt_lines(pts, color, alpha)
  for k = 1, #pts / 2 - 1 do
    gfx.line(pts[k * 2 - 1], pts[k * 2],
             pts[k * 2 + 1], pts[k * 2 + 2], color, alpha)
  end
end

-- gfx.bolt(x1, y1, x2, y2, color, alpha?): flickering, branching lightning
-- between two points; one branch off a middle vertex, ~40% of the span.
function gfx.bolt(x1, y1, x2, y2, color, alpha)
  local hi, lo = bolt_seed(x1, y1, x2, y2)
  local dx, dy = x2 - x1, y2 - y1
  local span = math.sqrt(dx * dx + dy * dy)
  local main
  main, hi, lo = bolt_points(x1, y1, x2, y2, span * 0.16, hi, lo)
  draw_bolt_lines(main, color, alpha)
  -- Branch off a middle vertex, angled off the local direction. The
  -- engine indexes main[len/2] + main[len/2 + 1] (0-based), which panics
  -- on a fully degenerate bolt; the shim skips the branch instead.
  local np = #main / 2
  local idx = math.floor(np / 2)
  if idx + 2 <= np then
    local mx, my = main[idx * 2 + 1], main[idx * 2 + 2]
    local bdx = main[idx * 2 + 3] - mx
    local bdy = main[idx * 2 + 4] - my
    local blen = span * 0.4
    local bx, by
    if bdx * bdx + bdy * bdy > F32_EPS then
      local nlen = math.sqrt(bdx * bdx + bdy * bdy)
      local nx, ny = bdx / nlen, bdy / nlen
      bx = mx + (nx * 0.7 - ny * 0.7) * blen
      by = my + (nx * 0.7 + ny * 0.7) * blen
    else
      bx = mx + blen
      by = my
    end
    local branch
    branch, hi, lo = bolt_points(mx, my, bx, by, blen * 0.3, hi, lo)
    draw_bolt_lines(branch, color, alpha)
  end
end

-- === the render seam (the draw tail) ===

-- Span-filled annulus between r_in and r_out around a snapped center, one
-- row rectangle per scanline (the gfx.circ_ex technique) with a pre-set
-- RGBA. shim approx: the engine builds a 48-segment ellipse ring and fills
-- its mitered stroke_closed band as one mesh; the shim's crisp pixel
-- annulus reads the same at game resolution.
local function ring_spans(cx, cy, r_out, r_in, color, alpha)
  if r_out <= 0 then return end
  if r_in < 0 then r_in = 0 end
  set_color(color, alpha)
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

-- Stroke an arc sweep as filled quads per segment (the gfx.line_ex
-- technique with a pre-set color): flat caps, no beveled joins.
-- shim approx: the engine strokes arc_points (RING_SEGS = 48 per turn)
-- through stroke_open + fill_polygon as one mesh with beveled joins.
local function stroke_arc(x, y, r, a0, a1, width, color, alpha)
  local sweep = a1 - a0
  if sweep > TAU then sweep = TAU end
  local segs = math.ceil(sweep / TAU * 48)  -- the engine's RING_SEGS = 48
  if segs < 1 then segs = 1 end
  set_color(color, alpha)
  for k = 0, segs - 1 do
    local a = a0 + sweep * k / segs
    local b = a0 + sweep * (k + 1) / segs
    local ax, ay = x + math.cos(a) * r, y + math.sin(a) * r
    local bx, by = x + math.cos(b) * r, y + math.sin(b) * r
    local dx, dy = bx - ax, by - ay
    local len = math.sqrt(dx * dx + dy * dy)
    if len > F32_EPS then
      local nx, ny = -dy / len * width / 2, dx / len * width / 2
      love.graphics.polygon("fill",
        ax + nx, ay + ny, bx + nx, by + ny,
        bx - nx, by - ny, ax - nx, ay - ny)
    end
  end
end

-- Renders one live Fire effect at `now` (fx.rs render's match arms, the
-- closed-form integrations verbatim).
local function render_fire(now, fx)
  if fx.kind == "burst" then
    local age = now - fx.born
    for i = 1, #fx.sparks do
      local s = fx.sparks[i]
      if age < s.life then
        -- Exponential drag: pos = p0 + v0 * (1 - e^-kt) / k, k = 3.
        local k = 3
        local travel = s.speed * (1 - math.exp(-k * age)) / k
        local head_x = fx.x + math.cos(s.angle) * travel
        local head_y = fx.y + math.sin(s.angle) * travel
        local fade = 1 - age / s.life
        local tail_t = age - 0.04
        if tail_t < 0 then tail_t = 0 end
        local tail_travel = s.speed * (1 - math.exp(-k * tail_t)) / k
        gfx.line(fx.x + math.cos(s.angle) * tail_travel,
                 fx.y + math.sin(s.angle) * tail_travel,
                 head_x, head_y, fx.color, fade)
      end
    end
  elseif fx.kind == "shockwave" then
    local t = (now - fx.born) / SHOCKWAVE_LIFE
    if t < 0 then t = 0 elseif t > 1 then t = 1 end
    local eased = 1 - (1 - t) * (1 - t)  -- ease-out
    local r = fx.radius * eased
    local width = (1 - t) * 3 + 0.5
    local alpha = 1 - t
    -- The engine's stroke straddles the path by width/2.
    ring_spans(fx.x, fx.y, r + width / 2, r - width / 2, fx.color, alpha)
  elseif fx.kind == "slash" then
    local t = (now - fx.born) / SLASH_LIFE
    if t < 0 then t = 0 elseif t > 1 then t = 1 end
    -- The swipe grows through its sweep (first half of the life), then
    -- thins and fades.
    local sweep_end = fx.a0 + (fx.a1 - fx.a0) * math.min(t * 2, 1)
    local alpha = 1 - t
    local width = (1 - t) * 2.5 + 0.5
    stroke_arc(fx.x, fx.y, fx.radius, fx.a0, sweep_end, width,
               fx.color, alpha)
  elseif fx.kind == "popup" then
    local t = (now - fx.born) / POPUP_LIFE
    if t < 0 then t = 0 elseif t > 1 then t = 1 end
    -- Hop: rises fast, settles (ease-out), then fades.
    local hop = 12 * (1 - (1 - t) * (1 - t))
    local alpha = 1 - t * t
    -- gfx.text routes through the custom font when one is loaded, the
    -- same user font the engine's popup draws with.
    if gfx.text then
      gfx.text(fx.text, fx.x, fx.y - hop, fx.color, alpha)
    else
      set_color(fx.color, alpha)
      love.graphics.print(fx.text, snap(fx.x), snap(fx.y - hop))
    end
  elseif fx.kind == "flash" then
    local t = (now - fx.born) / FLASH_LIFE
    if t < 0 then t = 0 elseif t > 1 then t = 1 end
    -- The hot core: grows a third of the way, fades hard. Slot 0 is true
    -- white (fx.rs shape_color(0, ...)).
    gfx.circ_fill(fx.x, fx.y, fx.radius * (0.7 + 0.3 * t), 0,
                  (1 - t) * (1 - t))
  elseif fx.kind == "shatter" then
    local t = (now - fx.born) / SHATTER_LIFE
    if t < 0 then t = 0 elseif t > 1 then t = 1 end
    -- Fade over the last 40% of the fall.
    local alpha = (1 - t) / 0.4
    if alpha > 1 then alpha = 1 end
    local img = type(load_img) == "function" and load_img(fx.name) or nil
    if img then
      love.graphics.setColor(1, 1, 1, alpha)
      local ft = t * SHATTER_LIFE
      local grav_half = 0.5 * SHATTER_GRAVITY
      for i = 1, #fx.shards do
        local s = fx.shards[i]
        -- Closed-form integration: p = p0 + v*t + g*t^2/2. The engine's
        -- raylib rotation is degrees; love.graphics.draw takes radians,
        -- so the spin applies directly.
        local cx = fx.x + s.dx + s.vx * ft
        local cy = fx.y + s.dy + s.vy * ft + grav_half * ft * ft
        love.graphics.draw(img, s.quad, cx, cy, s.spin * ft,
                           1, 1, s.sw / 2, s.sh / 2)
      end
    end
  end
end

-- Renders one Follow trail (fx.rs render's trail loop): the newest point
-- is the head (full width/alpha), older points taper to zero -- one quad
-- per segment, alpha per segment, so the band dissolves toward the tail.
local function render_trail(now, t)
  local pts = {}
  for i = 1, #t.points do
    local p = t.points[i]
    if now - p[1] <= TRAIL_LIFE then pts[#pts + 1] = p end
  end
  local n = #pts
  if n < 2 or t.width <= 0 then return end
  for i = 1, n - 1 do
    local p0, p1 = pts[i], pts[i + 1]
    local a0 = 1 - (now - p0[1]) / TRAIL_LIFE
    local a1 = 1 - (now - p1[1]) / TRAIL_LIFE
    if a0 < 0 then a0 = 0 end
    if a1 < 0 then a1 = 0 end
    if a0 > 0 or a1 > 0 then
      local dx, dy = p1[2] - p0[2], p1[3] - p0[3]
      local len = math.sqrt(dx * dx + dy * dy)
      if len > F32_EPS then
        local nx, ny = -dy / len, dx / len
        -- Width tapers from the head backward (i = 1 is the oldest point).
        local f0 = (i - 1) / (n - 1)
        local f1 = i / (n - 1)
        local w0 = t.width * f0
        local w1 = t.width * f1
        local mid_a = (a0 + a1) * 0.5
        if mid_a < 0 then mid_a = 0 end
        set_color(t.color, mid_a)
        love.graphics.polygon("fill",
          p0[2] + nx * w0 / 2, p0[3] + ny * w0 / 2,
          p1[2] + nx * w1 / 2, p1[3] + ny * w1 / 2,
          p1[2] - nx * w1 / 2, p1[3] - ny * w1 / 2,
          p0[2] - nx * w0 / 2, p0[3] - ny * w0 / 2)
      end
    end
  end
end

-- gfx.render_seam(): the draw-tail hook. Draws every live Fire effect and
-- every Follow trail on top of the game's own drawing (world coordinates;
-- the shim canvas carries no camera transform of its own). Runs the
-- engine's prune at the top, and costs ONE is_empty check when nothing is
-- live -- the contract fx.rs states for the render pass.
--
-- shim approx (first-frame visibility): the engine snapshots is_empty()
-- BEFORE _draw runs, so a Fire spawned during _draw first renders on the
-- NEXT frame; this seam runs after _draw, so same-frame spawns show one
-- frame earlier. Visually equivalent; no state difference.
function gfx.render_seam()
  if #fire == 0 and next(trails) == nil then return end
  local now = fx_now
  prune(now)
  for i = 1, #fire do
    render_fire(now, fire[i])
  end
  for _, t in pairs(trails) do
    render_trail(now, t)
  end
end

-- Registry-global alias of the seam for core.lua's pre-seed pattern (the
-- effect_tick precedent: core pre-seeds a no-op, the domain overwrites it,
-- the wiring calls it unconditionally). Same function as gfx.render_seam.
function fx_render_seam()
  gfx.render_seam()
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
--    DrawScope-drop mirror: the engine renders fx INSIDE the frame's draw
--    scope (camera live, sprite shader still bound) and resets the shader
--    only afterwards, for the flash/transition overlays
--    (src/session/frame.rs run_draw_alpha):
--      fx_render_seam()
--    Empty store = zero work: the seam's first line is one is_empty check.

-- ---------------------------------------------------------------------------
-- Image fx (wave 2): gfx.img_quad / gfx.img_outline / gfx.dissolve.
-- Port of src/core/api/gfx/draw.rs register_image_fx. All three read the
-- named image's CPU mirror (the gfx domain's img_data_cache registry) or
-- its texture; a missing image is the usual silent no-op.
-- ---------------------------------------------------------------------------

-- Deterministic per-pixel hash in 0..1 (the dissolve keep-mask): the
-- engine's (u * 73856093) XOR (v * 19349663), low 16 of the >>8 shift, all
-- 32-bit. Pure integer mix -- no RNG state, so a reload replays the same
-- dissolve. The xor walks bit-by-bit (no bitwise operators under LuaJIT).
local function bxor32(a, b)
  local r, bit = 0, 1
  for _ = 1, 32 do
    if (a % 2) ~= (b % 2) then r = r + bit end
    a = math.floor(a / 2)
    b = math.floor(b / 2)
    bit = bit * 2
    if a == 0 and b == 0 then break end
  end
  return r
end

local function pixel_hash(u, v)
  local x = bxor32((u * 73856093) % 4294967296, (v * 19349663) % 4294967296)
  return math.floor(x / 256) % 65536 / 65535.0
end

-- gfx.img_quad(name, x1, y1, x2, y2, x3, y3, x4, y4, alpha?): the image
-- bent to four corners (card flips, floors, walls). Corner order
-- (x1,y1)..(x4,y4) maps to UV (0,0), (1,0), (1,1), (0,1).
-- shim approx: the engine emits one rlgl textured quad with raylib's
-- backface-culling reversal; Love draws both windings, so the shoelace
-- reversal is a no-op here (the quad renders either way, UVs glued the
-- same).
function gfx.img_quad(name, x1, y1, x2, y2, x3, y3, x4, y4, a)
  local img = load_img(name)
  if not img then return end
  local verts = {
    { x1, y1, 0, 0 },
    { x2, y2, 1, 0 },
    { x3, y3, 1, 1 },
    { x4, y4, 0, 1 },
  }
  local ok, mesh = pcall(love.graphics.newMesh,
    { { "VertexPosition", "floatvec2" }, { "VertexTexCoord", "floatvec2" } },
    verts, "fan", "dynamic")
  if not ok or not mesh then return end
  mesh:setTexture(img)
  local alpha = a or 1.0
  love.graphics.setColor(1, 1, 1, alpha)
  love.graphics.draw(mesh)
  love.graphics.setColor(1, 1, 1, 1)
  mesh:release()
end

-- The 8-neighborhood for the outline stamp (diagonals included so the
-- outline hugs corners without pinching).
local NEIGHBORS_8 = {
  { -1, -1 }, { 0, -1 }, { 1, -1 },
  { -1, 0 },             { 1, 0 },
  { -1, 1 },  { 0, 1 },  { 1, 1 },
}

-- gfx.img_outline(name, x, y, c, alpha?): a 1px silhouette hugging the
-- image. Edge pixels (an opaque pixel with a transparent 8-neighbor) stamp
-- their slot color into the empty neighbors, then the image draws on top.
function gfx.img_outline(name, x, y, c, a)
  local img = load_img(name)
  local data = img_data_cache and img_data_cache[name]
  if not img or not data then return end
  local w, h = data:getDimensions()
  local sx, sy = snap(x), snap(y)
  local p = rgb(c)
  local alpha = a or 1.0
  love.graphics.setColor(p[1], p[2], p[3], alpha)
  local at = function(u, v)
    if u < 0 or v < 0 or u >= w or v >= h then return false end
    local r, g, b, pa = data:getPixel(u, v)
    return pa > 0
  end
  for v = 0, h - 1 do
    for u = 0, w - 1 do
      if at(u, v) then
        for _, nb in ipairs(NEIGHBORS_8) do
          if not at(u + nb[1], v + nb[2]) then
            love.graphics.rectangle("fill", sx + u + nb[1], sy + v + nb[2], 1, 1)
          end
        end
      end
    end
  end
  love.graphics.setColor(1, 1, 1, 1)
  love.graphics.draw(img, sx, sy)
end

-- gfx.dissolve(name, x, y, progress): the image breaking into pixels.
-- progress 0 = the plain image (one draw), 1 = gone; between, every pixel
-- whose deterministic hash fell below the progress disappears.
function gfx.dissolve(name, x, y, progress)
  local img = load_img(name)
  local data = img_data_cache and img_data_cache[name]
  if not img or not data then return end
  progress = progress or 0
  if progress < 0 then progress = 0 end
  if progress > 1 then progress = 1 end
  local sx, sy = snap(x), snap(y)
  if progress <= 0 then
    love.graphics.setColor(1, 1, 1, 1)
    love.graphics.draw(img, sx, sy)
    return
  end
  if progress >= 1 then return end
  local w, h = data:getDimensions()
  love.graphics.setColor(1, 1, 1, 1)
  for v = 0, h - 1 do
    for u = 0, w - 1 do
      if pixel_hash(u, v) >= progress then
        local r, g, b, a = data:getPixel(u, v)
        if a > 0 then
          love.graphics.draw(img, love.graphics.newQuad(u, v, 1, 1,
            img:getDimensions()), sx + u, sy + v)
        end
      end
    end
  end
end

-- Domain registration (docs/0114): install(S) attaches the export and
-- marks the domain as packed. fx merges into the shared gfx table (the
-- engine registers these on the same Lua surface), so __domains.fx points
-- at the same table; core's globals install publishes it once as _G.gfx.
return {
  name = "fx",
  install = function(S)
    S.gfx = gfx
    S.__domains.fx = S.gfx
  end,
}
