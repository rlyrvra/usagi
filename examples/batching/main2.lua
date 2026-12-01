-- Non-batching demo. Every gfx.* call in examples/batching is expressed
-- via its single-item counterpart. Same scene, same workload shape —
-- the direct baseline for comparing per-frame cost against the batched
-- version.
-- 
-- Works with the Official Usagi Engine to compare against.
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

  -- Starfield: one gfx.line per star (was gfx.lines).
  for _, s in ipairs(State.stars) do
    gfx.line(s.x, s.y, s.x + 4, s.y, s.color)
  end

  -- Particles: one gfx.circ_fill per particle (was gfx.circs_fill).
  for _, p in ipairs(State.particles) do
    gfx.circ_fill(p.x, p.y, 1.5, p.color)
  end

  -- Rotating triangles: one gfx.tri_fill per triangle (was gfx.tris_fill).
  for _, t in ipairs(State.triangles) do
    local v = tri_at(t.x, t.y, t.rot, t.size)
    gfx.tri_fill(v[1], v[2], v[3], v[4], v[5], v[6], t.color)
  end

  -- Bouncing entities: one gfx.rect_fill per entity (was gfx.rects_fill).
  for _, e in ipairs(State.entities) do
    gfx.rect_fill(e.x, e.y, e.w, e.h, e.color)
  end

  -- Scattered pixels: one gfx.px per pixel (was gfx.pxs).
  for _, p in ipairs(State.pixels) do
    gfx.px(p.x, p.y, p.color)
  end

  -- Sprite wave from sprites.png: one gfx.sspr_ex per sprite.
  -- (was gfx.sspr_batch — same tint/flip/rotation args so it stays
  -- an apples-to-apples comparison of the same pixel output.)
  for i = 1, NUM_SHEET_SPRITES do
    local x = 20 + (i - 1) * 0.55
    local y = usagi.GAME_H * 0.7 + math.sin(i * 0.3 + State.t * 2) * 15
    gfx.sspr_ex(
      0, 0, usagi.SPRITE_SIZE, usagi.SPRITE_SIZE,
      x, y, usagi.SPRITE_SIZE, usagi.SPRITE_SIZE,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1
    )
  end

  -- Damage pops: one gfx.text per pop (was gfx.texts).
  for _, p in ipairs(State.pops) do
    gfx.text(tostring(p.value), p.x, p.y, p.color, math.min(1, p.life))
  end

  -- Corner rosette.
  local rx, ry = usagi.GAME_W - 30, 30
  gfx.circ(rx, ry, 8,  gfx.COLOR_LIGHT_GRAY)
  gfx.circ(rx, ry, 12, gfx.COLOR_LIGHT_GRAY)
  gfx.circ(rx, ry, 16, gfx.COLOR_LIGHT_GRAY)

  gfx.circ_ex(rx, ry, 6, 2, gfx.COLOR_WHITE)

  for k = 0, 5 do
    local a = k * math.pi / 3 + State.t
    gfx.line_ex(
      rx + math.cos(a) * 6,  ry + math.sin(a) * 6,
      rx + math.cos(a) * 20, ry + math.sin(a) * 20,
      2, gfx.COLOR_ORANGE
    )
  end

  gfx.tri(rx - 6, ry - 2, rx + 6, ry - 2, rx, ry - 12, gfx.COLOR_PINK)

  gfx.rect_ex(4, usagi.GAME_H - 16, 280, 12, 1, gfx.COLOR_WHITE)

  -- HUD panel.
  gfx.rect_fill(4, 4, 190, 70, gfx.COLOR_BLACK, 0.7)
  gfx.rect_fill(4, usagi.GAME_H - 16, 280, 12, gfx.COLOR_BLACK, 0.7)

  gfx.rect(4, 4, 190, 70, gfx.COLOR_WHITE)

  gfx.text("non-batching demo", 8, 8,  gfx.COLOR_WHITE)
  gfx.text("circles: " .. NUM_PARTICLES, 8, 20, gfx.COLOR_LIGHT_GRAY)
  gfx.text("rects:   " .. NUM_ENTITIES,  8, 30, gfx.COLOR_LIGHT_GRAY)
  gfx.text("tris:    " .. NUM_TRIANGLES, 8, 40, gfx.COLOR_LIGHT_GRAY)
  gfx.text("pxs:     " .. NUM_PIXELS,    8, 50, gfx.COLOR_LIGHT_GRAY)
  gfx.text("no batches — individual calls", 8, usagi.GAME_H - 14, gfx.COLOR_LIGHT_GRAY)
end