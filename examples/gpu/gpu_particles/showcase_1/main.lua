-- name = GPU particle showcase
-- game_id = com.usagiengine.particle_showcase
--
-- Six scenes that push gfx.gpu_part_*: a spawn-and-forget particle pool whose
-- simulation runs in the vertex shader. After a spawn, Lua does NO per-particle
-- work: motion (velocity, gravity, analytic drag), size, rotation, palette-color
-- mix, alpha and flicker are all closed-form functions of age, drawn as ONE
-- instanced call. On GL 4.3 the compute layer adds attractor force fields.
--
--   1 FIREWORKS   rockets with trails; bursts shaped like hearts, stars, rings,
--                 spirals and willows - the shape comes purely from the
--                 initial velocities of the spawned particles
--   2 FOUNTAIN    650+ jets/s with gravity, mist, foam and ring splashes that
--                 are scheduled at each drop's analytic landing time
--   3 BLACK HOLE  (needs compute) a swarm on circular orbits around a central
--                 attractor + an orbiting companion; the mouse pulls / pushes
--   4 EXPLOSIONS  flash, double shockwave rings, fireball, stretched sparks,
--                 spinning debris, smoke, flickering embers + engine juice
--   5 WAND        a mouse trail of rainbow sparks, shaped bursts, ring pulses
--   6 BLIZZARD    snow blown around by a wind-spirit and your cursor (compute)
--
-- Controls:  1-6 or Z  scene      X  post-process on/off     C  scene special
--            V  clear              F  flip light/shock Y (see note)
--            mouse: see the hint line at the bottom of each scene
--
-- NOTE: if the shockwave looks vertically mirrored, press F. The HUD goes
-- through the post shader too, so keep it light.

local CAP = 60000
local SCENES = { "FIREWORKS", "FOUNTAIN", "BLACK HOLE", "EXPLOSIONS", "WAND", "BLIZZARD" }
local HINTS = {
  "click: launch rocket   C: finale volley",
  "mouse: aim  hold L: surge  C: rainbow",
  "hold L / R mouse: pull / push the swarm",
  "click: boom  hold R: carpet bomb  C: chain",
  "move: trail  L: shaped burst  hold R: rings",
  "cursor + wind spirit blow the snow  C: heavy",
}
local PAIRS = {
  { gfx.COLOR_YELLOW, gfx.COLOR_RED },
  { gfx.COLOR_PINK, gfx.COLOR_DARK_PURPLE },
  { gfx.COLOR_GREEN, gfx.COLOR_DARK_GREEN },
  { gfx.COLOR_BLUE, gfx.COLOR_INDIGO },
  { gfx.COLOR_PEACH, gfx.COLOR_ORANGE },
  { gfx.COLOR_WHITE, gfx.COLOR_LIGHT_GRAY },
  { gfx.COLOR_ORANGE, gfx.COLOR_BROWN },
}
local RAINBOW = { gfx.COLOR_RED, gfx.COLOR_ORANGE, gfx.COLOR_YELLOW, gfx.COLOR_GREEN,
                  gfx.COLOR_BLUE, gfx.COLOR_INDIGO, gfx.COLOR_PINK }
local KINDS = { "peony", "heart", "star", "ring", "spiral", "willow" }
local PI2 = math.pi * 2
local GRAV = 170 -- fountain gravity, px/s^2

local function rr(a, b) return a + math.random() * (b - a) end
local function pick(t) return t[math.random(#t)] end

-- All spawns of a frame go into one array and cross into the engine ONCE.
local out = {}
local function emit(spec) out[#out + 1] = spec end
local function flush()
  if #out > 0 then
    local ok, err = pcall(gfx.gpu_part_spawn, out)
    if not ok then S.err = tostring(err) end
  end
  out = {}
end
local function later(delay, fn) S.events[#S.events + 1] = { at = S.t + delay, fn = fn } end

local function rainbow_pair(t)
  local i = math.floor(t % 7) + 1
  return RAINBOW[i], RAINBOW[i % 7 + 1]
end

local function ring_flash(x, y, size_end, life, color, w)
  emit { x = x, y = y, life = life, size = 4, size_end = size_end, shape = "ring",
         ring_w = w or 2, color = color, alpha = 0.9, alpha_end = 0 }
end

local function kick(x, y, power) -- shockwave ripple + chromatic aberration
  S.shock = { x = x, y = y, t0 = S.t, p = power }
  S.ab = math.max(S.ab, 0.004 + 0.016 * power)
end

-- ---------------------------------------------------------------------------
-- Fireworks. The SHAPE of a burst is just the set of initial velocities.
-- ---------------------------------------------------------------------------
local function unit_shape(kind, a)
  if kind == "heart" then
    return (16 * math.sin(a) ^ 3) / 17,
           -(13 * math.cos(a) - 5 * math.cos(2 * a) - 2 * math.cos(3 * a) - math.cos(4 * a)) / 17
  elseif kind == "star" then
    local r = 0.35 + 0.65 * math.abs(math.cos(2.5 * a)) ^ 3
    return math.cos(a - math.pi / 2) * r, math.sin(a - math.pi / 2) * r
  end
  return math.cos(a), math.sin(a) -- ring
end

local function shaped_burst(kind, x, y, pair, speed, life)
  local n = (kind == "ring") and 70 or 110
  local pair2 = pick(PAIRS)
  for layer = 1, 2 do
    local k = (layer == 1) and 1 or 0.55
    local c1, c2 = pair[1], pair[2]
    if layer == 2 then c1, c2 = pair2[1], pair2[2] end
    for i = 0, n - 1 do
      local ux, uy = unit_shape(kind, i / n * PI2)
      emit { x = x, y = y, vx = ux * speed * k, vy = uy * speed * k, drag = 1.6, life = life,
             size = 3, size_end = 1.5, shape = "disc", color = c1, color_end = c2,
             alpha = 1, alpha_end = 0 }
    end
  end
end

local function firework_burst(x, y, kind)
  local pair = pick(PAIRS)
  if kind == "heart" or kind == "star" or kind == "ring" then
    shaped_burst(kind, x, y, pair, rr(78, 95), 2.4)
  elseif kind == "peony" then
    for _ = 1, 240 do
      local a = math.random() * PI2
      local sp = (math.random() < 0.7) and rr(85, 112) or rr(20, 80)
      emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, ay = 22, drag = 1.2,
             life = rr(1.4, 2.2), size = 3, size_end = 1, shape = "spark",
             color = pair[1], color_end = pair[2], alpha = 1, alpha_end = 0 }
    end
  elseif kind == "spiral" then
    for i = 0, 219 do
      local t = i / 220
      local a = t * math.pi * 6
      local sp = 20 + 95 * t
      emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, drag = 1.3, life = 2.2,
             size = 2.6, size_end = 1, shape = "disc", color = pair[1], color_end = pair[2],
             alpha = 1, alpha_end = 0 }
    end
  else -- willow: slow, heavy, golden, long-lived, flickering
    for _ = 1, 260 do
      local a = math.random() * PI2
      local sp = rr(30, 95)
      emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, ay = 26, drag = 0.7,
             life = rr(3, 4.4), size = 2, size_end = 1, shape = "spark",
             color = gfx.COLOR_YELLOW, color_end = gfx.COLOR_BROWN, alpha = 1, alpha_end = 0,
             flicker = 0.6 }
    end
  end
  for _ = 1, 60 do -- glitter: tiny flickering motes that linger
    local a = math.random() * PI2
    local sp = rr(5, 70)
    emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, ay = 30, drag = 0.8,
           life = rr(2.4, 3.6), size = 1, size_end = 1, shape = "disc", color = gfx.COLOR_WHITE,
           alpha = 1, alpha_end = 0, flicker = 1 }
  end
  emit { x = x, y = y, life = 0.14, size = 10, size_end = 44, shape = "disc", color = 0,
         alpha = 1, alpha_end = 0 }
  ring_flash(x, y, 75, 0.35, gfx.COLOR_WHITE, 2)
  kick(x, y, 0.3)
  effect.screen_shake(0.1, 0.8)
end

local function launch(tx, ty)
  local H = usagi.GAME_H
  local y0, g = H - 14, 70
  local h = math.max(y0 - ty, 20)
  local vy = -math.sqrt(2 * g * h)
  local T = -vy / g
  S.rockets[#S.rockets + 1] = { x = tx, y0 = y0, vy = vy, g = g, t0 = S.t, T = T,
                                ty = y0 - h, kind = pick(KINDS) }
  emit { x = tx, y = y0, vy = vy, ay = g, life = T, size = 3, size_end = 2, shape = "spark",
         color = gfx.COLOR_WHITE, color_end = gfx.COLOR_YELLOW, alpha = 1, alpha_end = 1 }
end

-- ---------------------------------------------------------------------------
-- Explosion: layered closed-form effects, all spawned in one batch.
-- ---------------------------------------------------------------------------
local function explosion(x, y, p)
  p = p or 1
  emit { x = x, y = y, life = 0.16, size = 14, size_end = 90 * p + 10, shape = "disc",
         color = 0, alpha = 1, alpha_end = 0 }
  emit { x = x, y = y, life = 0.5, size = 6, size_end = 150 * p, shape = "ring", ring_w = 3,
         color = gfx.COLOR_WHITE, alpha = 0.9, alpha_end = 0 }
  later(0.08, function()
    emit { x = x, y = y, life = 0.8, size = 6, size_end = 220 * p, shape = "ring", ring_w = 2,
           color = gfx.COLOR_YELLOW, color_end = gfx.COLOR_ORANGE, alpha = 0.8, alpha_end = 0 }
  end)
  for _ = 1, math.floor(70 * p) do -- fireball
    local a, sp = math.random() * PI2, rr(20, 90) * p
    emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, drag = 2.5,
           life = rr(0.5, 0.9), size = rr(8, 14) * p, size_end = 2, shape = "disc",
           color = gfx.COLOR_YELLOW, color_end = gfx.COLOR_RED, alpha = 1, alpha_end = 0 }
  end
  for _ = 1, math.floor(180 * p) do -- sparks, stretched along their velocity
    local a, sp = math.random() * PI2, rr(80, 260) * p
    emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp, ay = 120, drag = 1.3,
           life = rr(0.6, 1.4), size = 3, size_end = 1, shape = "spark",
           color = gfx.COLOR_WHITE, color_end = gfx.COLOR_ORANGE, alpha = 1, alpha_end = 0,
           flicker = 0.5 }
  end
  for _ = 1, math.floor(36 * p) do -- debris: tumbling squares under gravity
    local a, sp = math.random() * PI2, rr(60, 200) * p
    emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp - 40, ay = 260, drag = 0.2,
           life = rr(1.2, 2), size = rr(2, 4), rot = rr(0, 6), rot_end = rr(-14, 14),
           shape = "square", color = pick({ gfx.COLOR_BROWN, gfx.COLOR_DARK_GRAY, gfx.COLOR_LIGHT_GRAY }),
           alpha = 1, alpha_end = 0.3 }
  end
  for _ = 1, math.floor(36 * p) do -- smoke: slow, growing, fading
    emit { x = x + rr(-6, 6), y = y + rr(-6, 6), vx = rr(-14, 14), vy = rr(-40, -18), drag = 0.8,
           life = rr(2, 3.5), size = 8, size_end = 26 * p + 6, shape = "disc",
           color = gfx.COLOR_DARK_GRAY, color_end = gfx.COLOR_BLACK, alpha = 0.6, alpha_end = 0 }
  end
  for _ = 1, math.floor(50 * p) do -- embers that sparkle as they cool
    local a, sp = math.random() * PI2, rr(10, 60) * p
    emit { x = x, y = y, vx = math.cos(a) * sp, vy = math.sin(a) * sp - 20, ay = -8, drag = 0.6,
           life = rr(2, 4), size = 1.5, size_end = 1, shape = "disc",
           color = gfx.COLOR_ORANGE, color_end = gfx.COLOR_RED, alpha = 1, alpha_end = 0,
           flicker = 1 }
  end
  effect.screen_shake(0.18 + 0.35 * p, 2 + 3 * p)
  if p > 0.6 then effect.flash(0.05, gfx.COLOR_WHITE) end
  kick(x, y, p)
end

-- ---------------------------------------------------------------------------
-- Scenes
-- ---------------------------------------------------------------------------
local UP = {}

UP[1] = function(dt) -- FIREWORKS
  local W = usagi.GAME_W
  S.next = S.next - dt
  if S.next <= 0 then
    launch(rr(40, W - 40), rr(25, 95))
    S.next = rr(0.5, 1.3)
  end
  if input.mouse_pressed(input.MOUSE_LEFT) and input.mouse_over() then
    local mx, my = input.mouse()
    launch(mx, my)
  end
  if input.pressed(input.BTN3) then
    for i = 1, 8 do
      later(i * 0.12, function() launch(rr(30, W - 30), rr(20, 100)) end)
    end
  end
  for i = #S.rockets, 1, -1 do
    local r = S.rockets[i]
    local age = S.t - r.t0
    if age >= r.T then
      firework_burst(r.x, r.ty, r.kind)
      table.remove(S.rockets, i)
    else
      local y = r.y0 + r.vy * age + 0.5 * r.g * age * age
      for _ = 1, 3 do
        emit { x = r.x + rr(-1, 1), y = y, vx = rr(-12, 12), vy = rr(10, 40), ay = 30, drag = 1,
               life = rr(0.3, 0.7), size = 2, size_end = 0, shape = "disc",
               color = gfx.COLOR_ORANGE, color_end = gfx.COLOR_BROWN, alpha = 1, alpha_end = 0,
               flicker = 0.4 }
      end
    end
  end
end

UP[2] = function(dt) -- FOUNTAIN
  local W, H = usagi.GAME_W, usagi.GAME_H
  local mx = W / 2
  if input.mouse_over() then mx = input.mouse() end
  S.fx = S.fx + (mx - S.fx) * (1 - math.exp(-6 * dt))
  if input.pressed(input.BTN3) then S.rainbow = not S.rainbow end
  local rate = 650 * (input.mouse_held(input.MOUSE_LEFT) and 2.5 or 1)
  S.acc = S.acc + rate * dt
  local by = H - 14
  while S.acc >= 1 do
    S.acc = S.acc - 1
    local ang = -math.pi / 2 + math.sin(S.t * 0.8) * 0.28 + rr(-0.07, 0.07)
    local sp = rr(150, 175)
    local vx, vy = math.cos(ang) * sp, math.sin(ang) * sp
    local life = -2 * vy / GRAV -- lands back at the basin exactly when it dies
    local c1, c2 = gfx.COLOR_BLUE, gfx.COLOR_INDIGO
    if S.rainbow then c1, c2 = rainbow_pair(S.t * 2 + rr(0, 0.5)) end
    local x0 = S.fx + rr(-2, 2)
    emit { x = x0, y = by, vx = vx, vy = vy, ay = GRAV, life = life, size = 2.2, size_end = 1.4,
           shape = "disc", color = c1, color_end = c2, alpha = 1, alpha_end = 0.5 }
    if math.random() < 0.035 then
      local lx = x0 + vx * life
      later(life, function() ring_flash(lx, by, 12, 0.35, c1, 1) end)
    end
  end
  for _ = 1, 2 do -- mist
    emit { x = S.fx + rr(-8, 8), y = by - rr(0, 6), vx = rr(-10, 10), vy = rr(-25, -10), drag = 0.5,
           life = rr(1.2, 2), size = 6, size_end = 16, shape = "disc",
           color = gfx.COLOR_WHITE, color_end = gfx.COLOR_LIGHT_GRAY, alpha = 0.18, alpha_end = 0 }
  end
  for _ = 1, 3 do -- foam
    emit { x = S.fx + rr(-14, 14), y = by, vx = rr(-30, 30), vy = rr(-40, -10), ay = GRAV,
           life = 0.4, size = 1.5, size_end = 0.5, shape = "disc", color = 0, alpha = 1,
           alpha_end = 0, flicker = 0.5 }
  end
end

UP[3] = function(dt) -- BLACK HOLE
  local W, H = usagi.GAME_W, usagi.GAME_H
  local cx, cy = W / 2, H / 2 - 4
  local S0, R0 = 900, 170 -- central attractor: strength px/s^2, falloff radius
  S.acc = S.acc + 1500 * dt
  while S.acc >= 1 do
    S.acc = S.acc - 1
    local r = rr(30, 130)
    local a = math.random() * PI2
    -- circular-orbit speed for a force that falls off linearly with radius
    local vc = math.sqrt(math.max(r * S0 * (1 - r / R0), 1))
    local dir = (math.random() < 0.88) and 1 or -1
    local pair = (r < 60) and PAIRS[1] or (r < 95 and PAIRS[2] or PAIRS[4])
    emit { x = cx + math.cos(a) * r, y = cy + math.sin(a) * r,
           vx = -math.sin(a) * vc * dir * rr(0.92, 1.04), vy = math.cos(a) * vc * dir * rr(0.92, 1.04),
           life = rr(6, 11), size = rr(1.2, 2.6), size_end = 0.8,
           shape = (math.random() < 0.2) and "spark" or "disc",
           color = pair[1], color_end = pair[2], alpha = 0.95, alpha_end = 0 }
  end
  if S.compute then
    gfx.gpu_part_attractor_clear()
    gfx.gpu_part_attractor(cx, cy, S0, R0)
    local ang = S.t * 1.1
    gfx.gpu_part_attractor(cx + math.cos(ang) * 55, cy + math.sin(ang) * 34, 500, 70)
    if input.mouse_over() then
      local mx, my = input.mouse()
      if input.mouse_held(input.MOUSE_LEFT) then gfx.gpu_part_attractor(mx, my, 2200, 100)
      elseif input.mouse_held(input.MOUSE_RIGHT) then gfx.gpu_part_attractor(mx, my, -2200, 100) end
    end
  end
end

UP[4] = function(dt) -- EXPLOSIONS
  local W, H = usagi.GAME_W, usagi.GAME_H
  S.idle = S.idle + dt
  S.cool = S.cool - dt
  if input.mouse_pressed(input.MOUSE_LEFT) and input.mouse_over() then
    local mx, my = input.mouse()
    explosion(mx, my, 1)
    S.idle = 0
  end
  if input.mouse_held(input.MOUSE_RIGHT) and input.mouse_over() and S.cool <= 0 then
    local mx, my = input.mouse()
    explosion(mx + rr(-10, 10), my + rr(-10, 10), 0.4)
    S.cool = 0.11
    S.idle = 0
  end
  if input.pressed(input.BTN3) then
    for i = 1, 6 do
      later(i * 0.15, function() explosion(rr(40, W - 40), rr(30, H - 30), rr(0.5, 0.9)) end)
    end
  end
  if S.idle > 2.5 then
    explosion(rr(50, W - 50), rr(40, H - 40), 1)
    S.idle = 0
  end
end

UP[5] = function(dt) -- WAND
  local mx, my = input.mouse()
  local vx = util.clamp((mx - S.lmx) / math.max(dt, 1e-3), -400, 400)
  local vy = util.clamp((my - S.lmy) / math.max(dt, 1e-3), -400, 400)
  S.lmx, S.lmy = mx, my
  if not input.mouse_over() then return end
  local speed = math.sqrt(vx * vx + vy * vy)
  local c1, c2 = rainbow_pair(S.t * 1.2)
  for _ = 1, 4 + math.floor(speed * 0.05) do
    emit { x = mx + rr(-2, 2), y = my + rr(-2, 2), vx = vx * 0.25 + rr(-25, 25),
           vy = vy * 0.25 + rr(-25, 25), ay = 40, drag = 1.2, life = rr(0.5, 1.2),
           size = rr(2, 4), size_end = 0, rot = rr(0, 6), rot_end = rr(-8, 8),
           shape = pick({ "disc", "spark", "square" }), color = c1, color_end = c2,
           alpha = 1, alpha_end = 0, flicker = 0.5 }
  end
  if input.mouse_pressed(input.MOUSE_LEFT) then
    shaped_burst(pick({ "heart", "star", "ring" }), mx, my, { c1, c2 }, 85, 2.4)
    ring_flash(mx, my, 60, 0.4, c1, 2)
    kick(mx, my, 0.3)
  end
  if input.mouse_held(input.MOUSE_RIGHT) then
    S.ringt = S.ringt - dt
    if S.ringt <= 0 then
      emit { x = mx, y = my, life = 0.5, size = 2, size_end = 30, shape = "ring", ring_w = 1,
             color = c1, color_end = c2, alpha = 0.8, alpha_end = 0 }
      S.ringt = 0.06
    end
  end
  if S.compute then -- a weak well makes the trail swirl around the cursor
    gfx.gpu_part_attractor_clear()
    gfx.gpu_part_attractor(mx, my, 500, 80)
  end
end

UP[6] = function(dt) -- BLIZZARD
  local W, H = usagi.GAME_W, usagi.GAME_H
  if input.pressed(input.BTN3) then S.heavy = not S.heavy end
  S.acc = S.acc + (S.heavy and 1100 or 480) * dt
  while S.acc >= 1 do
    S.acc = S.acc - 1
    emit { x = rr(-20, W + 20), y = -4, vx = 14 + rr(-8, 8) + math.sin(S.t * 0.7) * 10,
           vy = rr(22, 60), drag = 0.1, life = 6.5, size = rr(1, 3), size_end = 1.5,
           shape = "disc", color = pick({ gfx.COLOR_WHITE, gfx.COLOR_WHITE, 0, gfx.COLOR_LIGHT_GRAY }),
           alpha = 0.9, alpha_end = 0.7, flicker = 0.15 }
  end
  local spx = (S.t * 40) % (W + 120) - 60
  local spy = H * 0.5 + math.sin(S.t * 1.3) * 50
  S.ringt = S.ringt - dt
  if S.ringt <= 0 then
    ring_flash(spx, spy, 22, 0.6, gfx.COLOR_LIGHT_GRAY, 1)
    S.ringt = 0.2
  end
  if S.compute then
    gfx.gpu_part_attractor_clear()
    gfx.gpu_part_attractor(spx, spy, -1800, 60) -- the wind spirit pushes snow away
    if input.mouse_over() then
      local mx, my = input.mouse()
      gfx.gpu_part_attractor(mx, my, -3000, 45)
    end
  end
end

local function set_scene(i)
  S.scene = i
  gfx.gpu_part_clear()
  if S.compute then pcall(gfx.gpu_part_attractor_clear) end
  S.events, S.rockets = {}, {}
  S.next, S.acc, S.idle, S.cool, S.ringt = 0.3, 0, 0, 0, 0
  S.shock = nil
  S.help = 4
  out = {}
end

function _init()
  S = {
    t = 0, help = 10, scene = 1, post = true, flip = 1, ab = 0.002,
    rainbow = false, heavy = false, events = {}, rockets = {},
    acc = 0, next = 0.3, idle = 0, cool = 0, ringt = 0, lmx = 0, lmy = 0,
    fx = usagi.GAME_W / 2, alive = 0, cnt_t = 0, sky = {}, win = {},
  }
  local caps = gfx.gpu_caps()
  S.backend, S.compute = caps.backend, caps.compute
  local ok, res = pcall(gfx.gpu_part_init, CAP)
  -- v2 init returns a 1-based pool handle (or false/nil on failure), not
  -- the v1 `true` -- accept the handle shape here.
  S.ok = ok and res ~= nil and res ~= false
  S.reason = (caps.particles == false) and "particle pool unavailable on " .. tostring(caps.backend) or nil

  -- a dark skyline for the scenes that have a ground
  local x = 0
  while x < usagi.GAME_W do
    local w, h = math.random(12, 26), math.random(14, 44)
    S.sky[#S.sky + 1] = { x, usagi.GAME_H - 12 - h, w, h, gfx.COLOR_DARK_BLUE }
    for _ = 1, math.floor(w * h / 90) do
      if math.random() < 0.5 then
        S.win[#S.win + 1] = { x + math.random(2, w - 3), usagi.GAME_H - 12 - math.random(3, h - 2),
                              gfx.COLOR_YELLOW, 0.6 }
      end
    end
    x = x + w + math.random(0, 3)
  end
  gfx.shader_set("glow")
  if S.ok then set_scene(1) end
end

function _update(dt)
  dt = math.min(dt, 1 / 30)
  S.t = S.t + dt
  S.help = S.help - dt
  if not S.ok then return end

  for i = 1, #SCENES do
    if input.key_pressed(input["KEY_" .. i]) then set_scene(i) end
  end
  if input.pressed(input.BTN1) then set_scene(S.scene % #SCENES + 1) end
  if input.pressed(input.BTN2) then
    S.post = not S.post
    gfx.shader_set(S.post and "glow" or nil)
  end
  if input.pressed(input.BTN4) then gfx.gpu_part_clear() end
  if input.key_pressed(input.KEY_F) then S.flip = 1 - S.flip end

  for i = #S.events, 1, -1 do -- scheduled spawns (splashes, volleys, delayed rings)
    local ev = S.events[i]
    if S.t >= ev.at then
      table.remove(S.events, i)
      ev.fn()
    end
  end
  UP[S.scene](dt)
  flush()

  S.ab = math.max(0.002, S.ab - dt * 0.05)
  S.cnt_t = S.cnt_t - dt
  if S.cnt_t <= 0 then
    S.alive = gfx.gpu_part_count()
    S.cnt_t = 0.25
  end
end

function _draw(dt)
  local W, H = usagi.GAME_W, usagi.GAME_H
  gfx.clear(gfx.COLOR_BLACK)
  -- The post shader wraps this whole frame (the fallback text included), so
  -- its uniforms must be set even on the degraded path -- a zero u_res NaNs
  -- the bloom loop and the frame reads as black.
  local sh = S.shock
  local sx, sy, sr, ss = 0, 0, 0, 0
  if sh then
    local age = S.t - sh.t0
    if age < 0.8 then
      sx, sy, sr, ss = sh.x, sh.y, age * 260 * (0.5 + sh.p * 0.5), 7 * (1 - age / 0.8) * sh.p
    end
  end
  gfx.shader_uniform("u_res", { W, H })
  gfx.shader_uniform("u_flip", S.flip)
  gfx.shader_uniform("u_bloom", 1.0)
  gfx.shader_uniform("u_aberr", S.ab or 0.002)
  gfx.shader_uniform("u_shock", { sx, sy, sr, ss })
  if not S.ok then
    gfx.text(S.reason or "gfx.gpu_part_init failed", 4, 4, gfx.COLOR_ORANGE)
    gfx.text("Needs desktop GL 3.3+ (see examples/gpu/dandelion.lua CPU fallback)", 4, 16, gfx.COLOR_LIGHT_GRAY)
    return
  end

  if S.scene == 1 or S.scene == 2 or S.scene == 6 then
    gfx.rects_fill(S.sky)
    gfx.pxs(S.win)
    gfx.rect_fill(0, H - 12, W, 12, gfx.COLOR_BLACK)
  end
  if S.scene == 2 then gfx.rect_fill(0, H - 14, W, 14, gfx.COLOR_DARK_BLUE, 0.85) end
  if S.scene == 6 then gfx.rect_fill(0, H - 6, W, 6, gfx.COLOR_WHITE, 0.9) end

  gfx.gpu_part_draw() -- ONE instanced call for the whole pool

  if S.scene == 3 then -- the hole itself, over the swarm
    gfx.circ_fill(W / 2, H / 2 - 4, 6, gfx.COLOR_BLACK)
    gfx.circ_ex(W / 2, H / 2 - 4, 7, 1, gfx.COLOR_ORANGE, 0.9)
  end

  -- HUD
  gfx.text(string.format("%d. %s", S.scene, SCENES[S.scene]), 4, 4, gfx.COLOR_LIGHT_GRAY)
  gfx.text(string.format("alive %d / %d  %s", S.alive, CAP,
    S.compute and "attractors: GPU" or "attractors: off (no compute)"), 4, 14, gfx.COLOR_DARK_GRAY)
  if (S.scene == 3 or S.scene == 6) and not S.compute then
    gfx.text("needs GL 4.3 compute for the force fields", 4, 24, gfx.COLOR_ORANGE)
  end
  if S.err then gfx.text(S.err, 4, 34, gfx.COLOR_RED) end
  if S.help > 0 then
    local a = math.min(1, S.help)
    gfx.text(HINTS[S.scene], 4, H - 22, gfx.COLOR_LIGHT_GRAY, a)
    gfx.text("1-6/Z scene  X post  C special  V clear  F flip", 4, H - 12, gfx.COLOR_LIGHT_GRAY, a)
  end
end