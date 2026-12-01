-- Batching demo. Every gfx.*_batch function exercised in one scene.
-- Compare with examples/bunnymark — same shape of workload, unbatched.
--
-- Needs sprites.png (sprite sheet) and sprites/character.png (named image)
-- at this directory's root for the two sprite waves. Both are silently
-- skipped when the file is absent, so the demo runs without them; the
-- other 12 batches render regardless.
--
-- Globals survive live reload; locals do not. Stash mutable state in `State`.

State = State or {
  particles = {}, entities = {}, triangles = {}, stars = {},
  pixels = {}, pops = {}, t = 0, spawn_timer = 0,
}

local NUM_PARTICLES = 1500
local NUM_ENTITIES = 200
local NUM_TRIANGLES = 60
local NUM_STARS = 1000
local NUM_PIXELS = 5000
local NUM_SHEET_SPRITES = 5000

local function rand(a, b) return a + math.random() * (b - a) end

local function wrap(v, lo, hi)
  if v < lo then return hi elseif v > hi then return lo end
  return v
end

-- Equilateral triangle centered at (cx, cy), rotated by `rot`, radius `size`.
-- Returns 6 numbers: x0, y0, x1, y1, x2, y2.
local function tri_at(cx, cy, rot, size)
  local r = {}
  for k = 0, 2 do
    local a = rot + k * 2.0943951  -- 2π/3
    r[#r + 1] = cx + math.cos(a) * size
    r[#r + 1] = cy + math.sin(a) * size
  end
  return r
end

function _init()
  State.t = 0
  State.spawn_timer = 0

  State.particles = {}
  for i = 1, NUM_PARTICLES do
    State.particles[i] = {
      x = rand(0, usagi.GAME_W), y = rand(0, usagi.GAME_H),
      vx = rand(-20, 20), vy = rand(-20, 20),
      color = math.random(2, 16),
    }
  end

  State.entities = {}
  for i = 1, NUM_ENTITIES do
    State.entities[i] = {
      x = rand(0, usagi.GAME_W - 8), y = rand(0, usagi.GAME_H - 8),
      vx = rand(-80, 80), vy = rand(-80, 80),
      w = math.random(3, 8), h = math.random(3, 8),
      color = math.random(2, 16),
    }
  end

  State.triangles = {}
  for i = 1, NUM_TRIANGLES do
    State.triangles[i] = {
      x = rand(20, usagi.GAME_W - 20), y = rand(20, usagi.GAME_H - 20),
      rot = rand(0, math.pi * 2), speed = rand(-2, 2), size = rand(4, 10),
      color = math.random(2, 16),
    }
  end

  State.stars = {}
  for i = 1, NUM_STARS do
    State.stars[i] = {
      x = rand(0, usagi.GAME_W), y = rand(0, usagi.GAME_H),
      vx = rand(-30, -8), color = math.random(6, 8),
    }
  end

  State.pixels = {}
  for i = 1, NUM_PIXELS do
    State.pixels[i] = {
      x = rand(0, usagi.GAME_W), y = rand(0, usagi.GAME_H),
      color = math.random(2, 16),
    }
  end

  State.pops = {}
end

function _update(dt)
  State.t = State.t + dt

  for _, p in ipairs(State.particles) do
    p.x = wrap(p.x + p.vx * dt, 0, usagi.GAME_W)
    p.y = wrap(p.y + p.vy * dt, 0, usagi.GAME_H)
  end

  for _, e in ipairs(State.entities) do
    e.x = e.x + e.vx * dt
    e.y = e.y + e.vy * dt
    if e.x < 0 then e.x = 0; e.vx = -e.vx end
    if e.x + e.w > usagi.GAME_W then e.x = usagi.GAME_W - e.w; e.vx = -e.vx end
    if e.y < 0 then e.y = 0; e.vy = -e.vy end
    if e.y + e.h > usagi.GAME_H then e.y = usagi.GAME_H - e.h; e.vy = -e.vy end
  end

  for _, t in ipairs(State.triangles) do
    t.rot = t.rot + t.speed * dt
  end

  for _, s in ipairs(State.stars) do
    s.x = s.x + s.vx * dt
    if s.x < 0 then s.x = usagi.GAME_W end
  end

  for i = #State.pops, 1, -1 do
    local p = State.pops[i]
    p.life = p.life - dt
    p.y = p.y + p.vy * dt
    if p.life <= 0 then table.remove(State.pops, i) end
  end

  State.spawn_timer = State.spawn_timer - dt
  if State.spawn_timer <= 0 then
    State.spawn_timer = 0.15
    State.pops[#State.pops + 1] = {
      x = rand(20, usagi.GAME_W - 40), y = rand(20, usagi.GAME_H - 20),
      vy = -20, life = 1.5, value = math.random(1, 999),
      color = math.random(9, 16),
    }
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)

  -- Starfield: lines batch.
  local lines = {}
  for i, s in ipairs(State.stars) do
    lines[i] = { s.x, s.y, s.x + 4, s.y, s.color }
  end
  gfx.lines(lines)

  -- Particles: circs_fill batch.
  local circs = {}
  for i, p in ipairs(State.particles) do
    circs[i] = { p.x, p.y, 1.5, p.color }
  end
  gfx.circs_fill(circs)

  -- Rotating triangles: tris_fill batch.
  local tris = {}
  for i, t in ipairs(State.triangles) do
    local v = tri_at(t.x, t.y, t.rot, t.size)
    tris[i] = { v[1], v[2], v[3], v[4], v[5], v[6], t.color }
  end
  gfx.tris_fill(tris)

  -- Bouncing entities: rects_fill batch.
  local rects = {}
  for i, e in ipairs(State.entities) do
    rects[i] = { e.x, e.y, e.w, e.h, e.color }
  end
  gfx.rects_fill(rects)

  -- Scattered pixels: pxs batch.
  local pxs = {}
  for i, p in ipairs(State.pixels) do
    pxs[i] = { p.x, p.y, p.color }
  end
  gfx.pxs(pxs)

  -- Sprite wave from sprites.png: sspr_batch. Flat {x1, y1, x2, y2, ...}
  -- positions. Silent no-op if no sprites.png is present.
  local positions = {}
  for i = 1, NUM_SHEET_SPRITES do
    positions[#positions + 1] = 20 + (i - 1) * 0.55
    positions[#positions + 1] = usagi.GAME_H * 0.7 + math.sin(i * 0.3 + State.t * 2) * 15
  end
  gfx.sspr_batch(
    0, 0, usagi.SPRITE_SIZE, usagi.SPRITE_SIZE,
    positions,
    usagi.SPRITE_SIZE, usagi.SPRITE_SIZE,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1
  )

  -- Character wave from sprites/character.png: img_sspr_batch. Same shape
  -- as sspr_batch, different asset source. Silent no-op when the file is
  -- missing. Whole image is used as the source rect, so it works at any
  -- character.png dimensions.
  local cw, ch = gfx.img_size("character")
  if cw and ch then
    local spacing = cw + 4
    local count = math.max(1, math.min(20, math.floor((usagi.GAME_W - 40) / spacing)))
    local positions = {}
    for i = 1, count do
      positions[#positions + 1] = 20 + (i - 1) * spacing
      positions[#positions + 1] = usagi.GAME_H * 0.5 + math.sin(i * 0.5 + State.t * 2) * 12
    end
    gfx.img_sspr_batch(
      "character", 0, 0, cw, ch,
      positions,
      cw, ch,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1
    )
  end

  -- Damage pops: texts batch. Text is coerced via tostring.
  local texts = {}
  for i, p in ipairs(State.pops) do
    texts[i] = { tostring(p.value), p.x, p.y, p.color, math.min(1, p.life) }
  end
  if #texts > 0 then
    gfx.texts(texts)
  end

  -- Corner rosette: exercises the outline / thick batches not covered
  -- elsewhere (circs, circs_ex, lines_ex, tris, rects_ex).
  local rx, ry = usagi.GAME_W - 30, 30
  local ring = {
    { rx, ry, 8, gfx.COLOR_LIGHT_GRAY },
    { rx, ry, 12, gfx.COLOR_LIGHT_GRAY },
    { rx, ry, 16, gfx.COLOR_LIGHT_GRAY },
  }
  gfx.circs(ring)

  local thick_ring = { { rx, ry, 6, 2, gfx.COLOR_WHITE } }
  gfx.circs_ex(thick_ring)

  local radial = {}
  for k = 0, 5 do
    local a = k * math.pi / 3 + State.t
    radial[k + 1] = {
      rx + math.cos(a) * 6, ry + math.sin(a) * 6,
      rx + math.cos(a) * 20, ry + math.sin(a) * 20,
      2, gfx.COLOR_ORANGE,
    }
  end
  gfx.lines_ex(radial)

  local outline_tris = {
    { rx - 6, ry - 2, rx + 6, ry - 2, rx, ry - 12, gfx.COLOR_PINK },
  }
  gfx.tris(outline_tris)

  local thick_rects = { { 4, usagi.GAME_H - 16, 280, 12, 1, gfx.COLOR_WHITE } }
  gfx.rects_ex(thick_rects)

  -- HUD panel: rects_fill + rects + texts batches.
  local hud_bg = {
    { 4, 4, 190, 70, gfx.COLOR_BLACK, 0.7 },
    { 4, usagi.GAME_H - 16, 280, 12, gfx.COLOR_BLACK, 0.7 },
  }
  gfx.rects_fill(hud_bg)

  local hud_outline = { { 4, 4, 190, 70, gfx.COLOR_WHITE } }
  gfx.rects(hud_outline)

  local hud_text = {
    { "batching demo", 8, 8, gfx.COLOR_WHITE },
    { "circles: " .. NUM_PARTICLES, 8, 20, gfx.COLOR_LIGHT_GRAY },
    { "rects:   " .. NUM_ENTITIES, 8, 30, gfx.COLOR_LIGHT_GRAY },
    { "tris:    " .. NUM_TRIANGLES, 8, 40, gfx.COLOR_LIGHT_GRAY },
    { "pxs:     " .. NUM_PIXELS, 8, 50, gfx.COLOR_LIGHT_GRAY },
    { "14/14 batches live", 8, usagi.GAME_H - 14, gfx.COLOR_LIGHT_GRAY },
  }
  gfx.texts(hud_text)
end