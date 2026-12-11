-- name = HD-2D lighting
-- game_id = com.usagiengine.hd2d_lighting
--
-- Ragnarok-style HD-2D diorama: a 3D world (ground tiles, a boxy house with
-- a pyramid roof, an island edge) seen through an orbiting perspective
-- camera, populated by 2D billboard sprites that always face the camera and
-- stay upright and pixel-crisp. Spin the camera and the world turns, the
-- sprites don't.
--
-- Pipeline:
--   1. Lua projects the 3D scene with a hand-rolled camera and draws it UNLIT
--      with plain gfx calls (tris for ground/walls, rect/circ for sprites).
--   2. Compute shaders (data/compute/fx.cs, rain.cs) simulate ~12k particles
--      in WORLD space and project them through the same camera on the GPU.
--   3. shaders/hd2d.fs lights it all: colored point lights (as squashed
--      ellipses, matching the ground foreshortening), glow/bloom, tilt-shift
--      bokeh DoF, haze, vignette.
--
-- Layout:  main.lua   shaders/hd2d.fs   shaders/hd2d_es.fs (web)
--          data/compute/fx.cs   data/compute/rain.cs
--
-- Controls:
--   Arrows / WASD   walk (relative to the camera, like RO)
--   Q / E           spin the camera        Mouse wheel   zoom
--   Middle-drag     orbit + tilt
--   Z mood (night/dusk/day)   X tilt-shift   C bloom   V rain   F flip light Y
--   Mouse: hold LEFT = whirlwind that sweeps up embers/dust/fireflies,
--          hold RIGHT = blast them away.
--
-- NOTE: if lights look vertically mirrored, press F (it depends on how the
-- engine hands the frame to the post shader). The HUD goes through the post
-- shader too, so it is shown briefly. No compute? The scene still runs with
-- a small CPU firefly fallback.

local WW, WD = 320, 192          -- world extent on the ground plane (x, z)
local FOCAL, DIST0 = 270, 270    -- perspective focal length / default camera distance
local MOODS = {
  { name = "night", ambient = { 0.17, 0.21, 0.40 }, light = 1.0 },
  { name = "dusk",  ambient = { 0.62, 0.45, 0.60 }, light = 0.8 },
  { name = "day",   ambient = { 1.00, 0.96, 0.86 }, light = 0.35 },
}
-- Ground positions are (x, z).
local TREES = { {40,52}, {72,34}, {22,126}, {282,138}, {150,24}, {300,66},
                {112,156}, {58,92}, {255,160}, {176,150} }
local LAMPS = { {92,74}, {200,126} }
local FIRE = { 150, 90 }
local CRYSTAL = { 274, 112 }
local HX0, HX1, HZ0, HZ1 = 200, 252, 36, 64   -- house footprint
local HWALL, HROOF = 26, 16                    -- wall / roof heights
local SHADOW = { tree = { 7, 1.3 }, lamp = { 3, 1.0 }, crystal = { 4, 0.8 }, player = { 4, 1.0 } }
local SUN = { -0.5, 0.8, 0.5 }  -- fake sun for face shading (normalized below)
do
  local l = math.sqrt(SUN[1] ^ 2 + SUN[2] ^ 2 + SUN[3] ^ 2)
  SUN = { SUN[1] / l, SUN[2] / l, SUN[3] / l }
end

local function rn(v) return math.floor(v + 0.5) end

-- ---------------------------------------------------------------------------
-- Camera: orbits the target at (tx, 0, tz). yaw 0 puts the camera south of the
-- target (+z) looking north. Basis vectors are cached for project().
-- ---------------------------------------------------------------------------
local function norm3(x, y, z)
  local l = math.sqrt(x * x + y * y + z * z)
  if l < 1e-6 then return 0, 0, 0 end
  return x / l, y / l, z / l
end

local function update_cam()
  local cp, sp = math.cos(S.pitch), math.sin(S.pitch)
  local cy, sy = math.cos(S.yaw), math.sin(S.yaw)
  local ox, oy, oz = sy * cp * S.dist, sp * S.dist, cy * cp * S.dist
  S.cam = { S.tx + ox, oy, S.tz + oz }
  local fx, fy, fz = norm3(-ox, -oy, -oz)
  local rx, rz = -fz, fx -- cross(f, up)
  local rl = math.sqrt(rx * rx + rz * rz)
  rx, rz = rx / rl, rz / rl
  S.f = { fx, fy, fz }
  S.r = { rx, 0, rz }
  S.u = { -rz * fy, rz * fx - rx * fz, rx * fy } -- cross(right, f)
end

-- World point -> game pixels. Returns sx, sy, depth (distance along the view axis).
local function project(x, y, z)
  local c, f, r, u = S.cam, S.f, S.r, S.u
  local dx, dy, dz = x - c[1], y - c[2], z - c[3]
  local zc = dx * f[1] + dy * f[2] + dz * f[3]
  local zs = math.max(zc, 1)
  return usagi.GAME_W / 2 + (dx * r[1] + dy * r[2] + dz * r[3]) * FOCAL / zs,
         usagi.GAME_H / 2 - (dx * u[1] + dy * u[2] + dz * u[3]) * FOCAL / zs, zc
end

-- Mouse ray -> world point on the horizontal plane y = 10 (nil if no hit).
local function mouse_world()
  local W, H = usagi.GAME_W, usagi.GAME_H
  local mx, my = input.mouse()
  local px, py = (mx - W / 2) / FOCAL, -(my - H / 2) / FOCAL
  local c, f, r, u = S.cam, S.f, S.r, S.u
  local dx = f[1] + r[1] * px + u[1] * py
  local dy = f[2] + r[2] * px + u[2] * py
  local dz = f[3] + r[3] * px + u[3] * py
  if math.abs(dy) < 1e-4 then return nil end
  local t = (10 - c[2]) / dy
  if t <= 0 then return nil end
  return c[1] + dx * t, 10, c[3] + dz * t
end

-- ---------------------------------------------------------------------------
-- House mesh (a real 3D box + hipped roof, rebuilt into faces once).
-- ---------------------------------------------------------------------------
local function make_faces()
  local cx, cy, cz = (HX0 + HX1) / 2, HWALL / 2, (HZ0 + HZ1) / 2
  local F = {}
  local function face(verts, color, kind)
    local mx, my, mz = 0, 0, 0
    for _, v in ipairs(verts) do mx, my, mz = mx + v[1], my + v[2], mz + v[3] end
    local n = #verts
    mx, my, mz = mx / n, my / n, mz / n
    local a, b, c = verts[1], verts[2], verts[3]
    local ux, uy, uz = b[1] - a[1], b[2] - a[2], b[3] - a[3]
    local vx, vy, vz = c[1] - a[1], c[2] - a[2], c[3] - a[3]
    local nx, ny, nz = norm3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx)
    if nx * (mx - cx) + ny * (my - cy) + nz * (mz - cz) < 0 then nx, ny, nz = -nx, -ny, -nz end
    F[#F + 1] = { v = verts, c = color, kind = kind, cx = mx, cy = my, cz = mz, n = { nx, ny, nz } }
  end
  local W = HWALL
  face({ { HX0, 0, HZ1 }, { HX1, 0, HZ1 }, { HX1, W, HZ1 }, { HX0, W, HZ1 } }, gfx.COLOR_PEACH, "front")
  face({ { HX0, 0, HZ0 }, { HX1, 0, HZ0 }, { HX1, W, HZ0 }, { HX0, W, HZ0 } }, gfx.COLOR_PEACH, "wall")
  face({ { HX0, 0, HZ0 }, { HX0, 0, HZ1 }, { HX0, W, HZ1 }, { HX0, W, HZ0 } }, gfx.COLOR_PEACH, "wall")
  face({ { HX1, 0, HZ0 }, { HX1, 0, HZ1 }, { HX1, W, HZ1 }, { HX1, W, HZ0 } }, gfx.COLOR_PEACH, "wall")
  local e1, e2 = { HX0 - 3, W, HZ0 - 3 }, { HX1 + 3, W, HZ0 - 3 }
  local e3, e4 = { HX1 + 3, W, HZ1 + 3 }, { HX0 - 3, W, HZ1 + 3 }
  local ap = { cx, W + HROOF, cz }
  face({ e1, e2, ap }, gfx.COLOR_RED, "roof")
  face({ e2, e3, ap }, gfx.COLOR_RED, "roof")
  face({ e3, e4, ap }, gfx.COLOR_RED, "roof")
  face({ e4, e1, ap }, gfx.COLOR_RED, "roof")
  return F
end

-- ---------------------------------------------------------------------------
-- GPU effects (compute). Each group is one SSBO pair + one dispatch + draw.
-- Body = 10 floats / particle; Lua only seeds `seed`, the shaders do spawning
-- and randomness themselves.
-- ---------------------------------------------------------------------------
local ok_ffi, ffi = pcall(require, "ffi")

local FX = {
  { name = "motes",  kind = 1, n = 9000, size = 1, mode = 0 },
  { name = "rain",   rain = true, n = 3500 },
  { name = "embers", kind = 0, n = 2500, size = 2, mode = 1 },
  { name = "sparks", kind = 3, n = 260,  size = 2, mode = 1 },
  { name = "flies",  kind = 2, n = 60,   size = 3, mode = 1 },
  { name = "bokeh",  kind = 4, n = 40,   size = { 14, 9, 5 }, mode = 1 },
}

local function seeded_blob(n)
  if ok_ffi then
    local buf = ffi.new("float[?]", n * 10)
    for i = 0, n - 1 do buf[i * 10 + 8] = math.random() end
    return ffi.string(buf, n * 40)
  end
  local per, chunks = 4096, {}
  for base = 0, n - 1, per do
    local m = math.min(per, n - base)
    local args = {}
    for _ = 1, m do
      for k = 1, 10 do args[#args + 1] = (k == 9) and math.random() or 0 end
    end
    chunks[#chunks + 1] = string.pack("<" .. ("f"):rep(m * 10), table.unpack(args))
  end
  return table.concat(chunks)
end

local function fx_init()
  local caps = gfx.gpu_caps()
  if not caps.compute then
    S.fx_msg = "no compute on " .. caps.backend .. ": CPU fireflies only"
    return
  end
  local ok, err = pcall(function()
    local progs = {
      particles = gfx.compute_load(usagi.read_text("compute/fx.cs")),
      rain = gfx.compute_load(usagi.read_text("compute/rain.cs")),
    }
    for _, g in ipairs(FX) do
      g.body = gfx.ssbo_create(g.n * 40, seeded_blob(g.n), "stream")
      g.state = gfx.ssbo_create(g.n * 24, nil, "stream") -- written by the shader
      g.groups = math.ceil(g.n / 256)
    end
    S.fx = progs
  end)
  if not ok then
    print("hd2d fx failed: " .. tostring(err))
    S.fx = nil
    S.fx_msg = "compute fx failed (see console)"
  end
end

-- One frame of GPU particles: dispatch + draw each group, back to front.
local function fx_frame(dt)
  local W, H = usagi.GAME_W, usagi.GAME_H
  local mk = 0
  local wx, wy, wz = 0, 0, 0
  if input.mouse_over() then
    if input.mouse_held(input.MOUSE_LEFT) then mk = 1
    elseif input.mouse_held(input.MOUSE_RIGHT) then mk = -1 end
    if mk ~= 0 then
      local mx_, my_, mz_ = mouse_world()
      if mx_ then wx, wy, wz = mx_, my_, mz_ else mk = 0 end
    end
  end
  local p, r = S.fx.particles, S.fx.rain
  for _, prog in ipairs({ p, r }) do
    gfx.compute_uniform(prog, "u_dt", dt)
    gfx.compute_uniform(prog, "u_time", S.t)
    gfx.compute_uniform(prog, "u_screen", { W, H })
    gfx.compute_uniform(prog, "u_focal", FOCAL)
    gfx.compute_uniform(prog, "u_zref", S.dist)
    gfx.compute_uniform(prog, "u_cam", S.cam)
    gfx.compute_uniform(prog, "u_right", S.r)
    gfx.compute_uniform(prog, "u_up", S.u)
    gfx.compute_uniform(prog, "u_fwd", S.f)
  end
  local fire, crystal, lantern = S.lights[1], S.lights[4], S.lights[6]
  gfx.compute_uniform(p, "u_player", { S.px, 0, S.pz })
  gfx.compute_uniform(p, "u_lantern", { lantern.x, lantern.y, lantern.z })
  gfx.compute_uniform(p, "u_fire", { fire.x, fire.y, fire.z })
  gfx.compute_uniform(p, "u_crystal", { crystal.x, crystal.y, crystal.z })
  gfx.compute_uniform(p, "u_mouse", { wx, wy, wz, mk })
  gfx.compute_uniform(r, "u_slot", gfx.COLOR_LIGHT_GRAY)

  for _, g in ipairs(FX) do
    if g.rain then
      if S.rain then
        gfx.compute_dispatch(r, g.groups, 1, 1, { g.state, g.body })
        gfx.gpu_lines_draw(g.state, g.n)
      end
    else
      gfx.compute_uniform(p, "u_kind", g.kind)
      gfx.compute_dispatch(p, g.groups, 1, 1, { g.state, g.body })
      if type(g.size) == "table" then
        for _, sz in ipairs(g.size) do gfx.gpu_points_draw(g.state, g.n, sz, g.mode) end
      else
        gfx.gpu_points_draw(g.state, g.n, g.size, g.mode)
      end
    end
  end
end

-- ---------------------------------------------------------------------------
function _init()
  S = {
    px = 150, pz = 118, t = 0, mood = 1, rain = false,
    tilt = true, bloom = true, flip = 1, help = 8,
    yaw = 0.5, pitch = 0.72, dist = DIST0, tx = 160, tz = 96,
    lmx = 0, lmy = 0, lights = {}, flies = {}, faces = make_faces(),
  }
  for i = 1, 20 do
    S.flies[i] = { bx = math.random(10, 310), by = 3 + math.random() * 25,
                   bz = math.random(10, 185), ph = math.random() * 6.28 }
  end
  update_cam()
  gfx.shader_set("hd2d")
  fx_init()
end

local function flicker(t, seed)
  return 1 + 0.10 * math.sin(t * 23 + seed) + 0.07 * math.sin(t * 37 + seed * 2) + 0.04 * math.sin(t * 61)
end

-- Six lights max (the shader has six uniform slots). World positions;
-- they are projected to the screen at draw time.
local function build_lights()
  local m, t = MOODS[S.mood].light, S.t
  local f = flicker(t, 0)
  local rx, rz = S.r[1], S.r[3] -- screen-right along the ground
  S.lights = {
    { x = FIRE[1], y = 6, z = FIRE[2], r = 78 * f, i = 1.5 * m, c = { 1.0, 0.55, 0.20 } },
    { x = LAMPS[1][1], y = 15, z = LAMPS[1][2], r = 62, i = 1.1 * m * (0.97 + 0.03 * flicker(t, 3)), c = { 1.0, 0.85, 0.50 } },
    { x = LAMPS[2][1], y = 15, z = LAMPS[2][2], r = 62, i = 1.1 * m * (0.97 + 0.03 * flicker(t, 7)), c = { 1.0, 0.85, 0.50 } },
    { x = CRYSTAL[1], y = 8, z = CRYSTAL[2], r = 55 * (1 + 0.08 * math.sin(t * 2)),
      i = (1.2 + 0.3 * math.sin(t * 2.5)) * m, c = { 0.30, 0.70, 1.00 } },
    { x = HX0 + 13.5, y = 11, z = HZ1 + 1, r = 34, i = 1.0 * m, c = { 1.0, 0.80, 0.40 } },
    { x = S.px + rx * 4, y = 8, z = S.pz + rz * 4, r = 52, i = 1.1 * m * (0.96 + 0.04 * flicker(t, 11)), c = { 1.0, 0.90, 0.70 } },
  }
end

local function collide()
  for _, p in ipairs(TREES) do
    local dx, dz = S.px - p[1], S.pz - p[2]
    local d = math.sqrt(dx * dx + dz * dz)
    if d < 6 and d > 0.001 then S.px, S.pz = p[1] + dx / d * 6, p[2] + dz / d * 6 end
  end
  local x0, x1, z0, z1 = HX0 - 4, HX1 + 4, HZ0 - 4, HZ1 + 4
  if S.px > x0 and S.px < x1 and S.pz > z0 and S.pz < z1 then
    local l, r, t, b = S.px - x0, x1 - S.px, S.pz - z0, z1 - S.pz
    local m = math.min(l, r, t, b)
    if m == l then S.px = x0 elseif m == r then S.px = x1 elseif m == t then S.pz = z0 else S.pz = z1 end
  end
end

function _update(dt)
  dt = math.min(dt, 1 / 30)
  S.t = S.t + dt
  S.help = S.help - dt

  -- Camera spin / zoom / tilt
  if input.held(input.BTN5) then S.yaw = S.yaw - 1.8 * dt end
  if input.held(input.BTN6) then S.yaw = S.yaw + 1.8 * dt end
  local mx, my = input.mouse()
  if input.mouse_held(input.MOUSE_MIDDLE) then
    S.yaw = S.yaw - (mx - S.lmx) * 0.012
    S.pitch = S.pitch + (my - S.lmy) * 0.008
  end
  S.lmx, S.lmy = mx, my
  S.pitch = util.clamp(S.pitch, 0.45, 1.35)
  S.dist = util.clamp(S.dist - input.mouse_scroll() * 15, 140, 450)

  -- Walk relative to the camera: "up" is away from the camera on the ground.
  local ix = (input.held(input.RIGHT) and 1 or 0) - (input.held(input.LEFT) and 1 or 0)
  local iy = (input.held(input.DOWN) and 1 or 0) - (input.held(input.UP) and 1 or 0)
  if ix ~= 0 or iy ~= 0 then
    local l = math.sqrt(ix * ix + iy * iy)
    ix, iy = ix / l, iy / l
    local cy, sy = math.cos(S.yaw), math.sin(S.yaw)
    local rgx, rgz = cy, -sy     -- ground right
    local fwx, fwz = -sy, -cy    -- ground forward (away from the camera)
    S.px = S.px + (rgx * ix - fwx * iy) * 55 * dt
    S.pz = S.pz + (rgz * ix - fwz * iy) * 55 * dt
    S.px = util.clamp(S.px, 8, WW - 8)
    S.pz = util.clamp(S.pz, 8, WD - 8)
    collide()
  end

  -- The camera follows the player, blended toward the diorama's center.
  local gx, gz = WW / 2 + (S.px - WW / 2) * 0.6, WD / 2 + (S.pz - WD / 2) * 0.6
  local k = 1 - math.exp(-4 * dt)
  S.tx, S.tz = S.tx + (gx - S.tx) * k, S.tz + (gz - S.tz) * k
  update_cam()

  local pressed = false
  if input.pressed(input.BTN1) then S.mood = S.mood % #MOODS + 1; pressed = true end
  if input.pressed(input.BTN2) then S.tilt = not S.tilt; pressed = true end
  if input.pressed(input.BTN3) then S.bloom = not S.bloom; pressed = true end
  if input.pressed(input.BTN4) then S.rain = not S.rain; pressed = true end
  if input.key_pressed(input.KEY_F) then S.flip = 1 - S.flip; pressed = true end
  if pressed then S.help = 3 end

  build_lights()
end

-- ---------------------------------------------------------------------------
-- Drawing
-- ---------------------------------------------------------------------------
local function draw_skirts()
  -- The island's side walls: only the faces turned toward the camera.
  local D = 16
  local sides = {
    { 0, 0, WW, 0, 0, -1 }, { WW, 0, WW, WD, 1, 0 },
    { WW, WD, 0, WD, 0, 1 }, { 0, WD, 0, 0, -1, 0 },
  }
  local c = S.cam
  local tris = {}
  for _, s in ipairs(sides) do
    local mx, mz = (s[1] + s[3]) / 2, (s[2] + s[4]) / 2
    if s[5] * (c[1] - mx) + s[6] * (c[3] - mz) > 0 then
      local a = { project(s[1], 0, s[2]) }
      local b = { project(s[3], 0, s[4]) }
      local b2 = { project(s[3], -D, s[4]) }
      local a2 = { project(s[1], -D, s[2]) }
      local x1, y1, x2, y2 = rn(a[1]), rn(a[2]), rn(b[1]), rn(b[2])
      local x3, y3, x4, y4 = rn(b2[1]), rn(b2[2]), rn(a2[1]), rn(a2[2])
      tris[#tris + 1] = { x1, y1, x2, y2, x3, y3, gfx.COLOR_BROWN }
      tris[#tris + 1] = { x1, y1, x3, y3, x4, y4, gfx.COLOR_BROWN }
      tris[#tris + 1] = { x1, y1, x2, y2, x3, y3, gfx.COLOR_BLACK, 0.35 }
      tris[#tris + 1] = { x1, y1, x3, y3, x4, y4, gfx.COLOR_BLACK, 0.35 }
    end
  end
  gfx.tris_fill(tris)
end

local function draw_ground()
  local V = {}
  for tz = 0, 12 do
    V[tz] = {}
    for tx = 0, 20 do
      local sx, sy = project(tx * 16, 0, tz * 16)
      V[tz][tx] = { rn(sx), rn(sy) }
    end
  end
  local tris, pxs = {}, {}
  for tz = 0, 11 do
    for tx = 0, 19 do
      local path = (tz == 6 and tx <= 14) or (tx == 14 and tz >= 4 and tz <= 6)
      local h = (tx * 37 + tz * 91 + tx * tz * 13) % 7
      local a, b, c, d = V[tz][tx], V[tz][tx + 1], V[tz + 1][tx + 1], V[tz + 1][tx]
      local col = path and gfx.COLOR_BROWN or gfx.COLOR_DARK_GREEN
      tris[#tris + 1] = { a[1], a[2], b[1], b[2], c[1], c[2], col }
      tris[#tris + 1] = { a[1], a[2], c[1], c[2], d[1], d[2], col }
      if path and h < 4 then
        local sx, sy = project(tx * 16 + 4 + h * 2, 0, tz * 16 + 5 + h)
        pxs[#pxs + 1] = { sx, sy, gfx.COLOR_LIGHT_GRAY }
      elseif not path and h < 3 then
        local sx, sy = project(tx * 16 + 5 + h * 3, 0, tz * 16 + 7)
        pxs[#pxs + 1] = { sx, sy, gfx.COLOR_GREEN }
        pxs[#pxs + 1] = { sx + 1, sy - 1, gfx.COLOR_GREEN }
      end
    end
  end
  gfx.tris_fill(tris)
  gfx.pxs(pxs)
end

-- Ground blob shadow, pushed away from the nearby lights (world space).
local function disc(out, x, z, r, a)
  local SEG = 8
  local cx, cy = project(x, 0, z)
  cx, cy = rn(cx), rn(cy)
  local px, py
  for i = 0, SEG do
    local ang = i / SEG * math.pi * 2
    local sx, sy = project(x + math.cos(ang) * r, 0, z + math.sin(ang) * r)
    sx, sy = rn(sx), rn(sy)
    if i > 0 then out[#out + 1] = { cx, cy, px, py, sx, sy, gfx.COLOR_BLACK, a } end
    px, py = sx, sy
  end
end

local function shadow_dir(x, z)
  local sx, sz, w = 0, 0, 0
  for _, l in ipairs(S.lights) do
    local dx, dz = x - l.x, z - l.z
    local d = math.sqrt(dx * dx + dz * dz) + 0.001
    local k = math.max(0, 1 - d / l.r)
    k = k * k * l.i
    sx, sz, w = sx + dx / d * k, sz + dz / d * k, w + k
  end
  return sx / (w + 0.3), sz / (w + 0.3)
end

local function draw_shadows(ents)
  local out = {}
  for _, e in ipairs(ents) do
    local s = SHADOW[e.kind]
    if s then
      local ox, oz = shadow_dir(e.wx, e.wz)
      local len = s[1] * 1.2 * s[2]
      disc(out, e.wx + ox * len * 0.5, e.wz + oz * len * 0.5, s[1], 0.30)
      disc(out, e.wx + ox * len, e.wz + oz * len, s[1] * 0.8, 0.25)
    end
  end
  -- house: its footprint, thrown away from the lights
  local ox, oz = shadow_dir((HX0 + HX1) / 2, (HZ0 + HZ1) / 2)
  local function pt(x, z) local sx, sy = project(x + ox * 14, 0, z + oz * 14); return rn(sx), rn(sy) end
  local x1, y1 = pt(HX0, HZ0)
  local x2, y2 = pt(HX1, HZ0)
  local x3, y3 = pt(HX1, HZ1)
  local x4, y4 = pt(HX0, HZ1)
  out[#out + 1] = { x1, y1, x2, y2, x3, y3, gfx.COLOR_BLACK, 0.30 }
  out[#out + 1] = { x1, y1, x3, y3, x4, y4, gfx.COLOR_BLACK, 0.30 }
  gfx.tris_fill(out)
end

-- Billboard sprites: s = perspective scale; (x, y) = screen position of the base.
local function R(x, y, s, dx, dy, w, h, c)
  gfx.rect_fill(rn(x + dx * s), rn(y + dy * s), math.max(1, rn(w * s)), math.max(1, rn(h * s)), c)
end
local function C(x, y, s, dx, dy, r, c)
  gfx.circ_fill(rn(x + dx * s), rn(y + dy * s), math.max(1, r * s), c)
end
local function TRI(x, y, s, x1, y1, x2, y2, x3, y3, c)
  gfx.tri_fill(rn(x + x1 * s), rn(y + y1 * s), rn(x + x2 * s), rn(y + y2 * s),
    rn(x + x3 * s), rn(y + y3 * s), c)
end

local DRAW = {}
function DRAW.tree(x, y, s)
  R(x, y, s, -2, -9, 4, 9, gfx.COLOR_BROWN)
  C(x, y, s, 0, -17, 11, gfx.COLOR_DARK_GREEN)
  C(x, y, s, -3, -20, 7, gfx.COLOR_GREEN)
end
function DRAW.lamp(x, y, s)
  R(x, y, s, -1, -14, 2, 14, gfx.COLOR_DARK_GRAY)
  C(x, y, s, 0, -15, 3.5, gfx.COLOR_YELLOW)
  C(x, y, s, 0, -15, 1.6, gfx.COLOR_WHITE)
end
function DRAW.fire(x, y, s)
  local f = 1 + 0.15 * math.sin(S.t * 19) + 0.1 * math.sin(S.t * 31)
  R(x, y, s, -6, -2, 12, 3, gfx.COLOR_BROWN)
  R(x, y, s, -4, -4, 8, 3, gfx.COLOR_DARK_PURPLE)
  C(x, y, s, 0, -6, 5 * f, gfx.COLOR_ORANGE)
  C(x, y, s, 0, -7, 3.2 * f, gfx.COLOR_YELLOW)
  C(x, y, s, 0, -7, 1.5, gfx.COLOR_WHITE)
end
function DRAW.crystal(x, y, s)
  TRI(x, y, s, 0, -16, -5, -7, 5, -7, gfx.COLOR_BLUE)
  TRI(x, y, s, -5, -7, 5, -7, 0, 0, gfx.COLOR_INDIGO)
  C(x, y, s, 0, -8, 1.5, gfx.COLOR_WHITE)
end
function DRAW.player(x, y, s)
  R(x, y, s, -3, -10, 6, 8, gfx.COLOR_INDIGO)
  R(x, y, s, -3, -2, 2, 2, gfx.COLOR_DARK_GRAY)
  R(x, y, s, 1, -2, 2, 2, gfx.COLOR_DARK_GRAY)
  C(x, y, s, 0, -13, 3.5, gfx.COLOR_PEACH)
  R(x, y, s, -3, -17, 6, 3, gfx.COLOR_BROWN)
  R(x, y, s, 4, -7, 2, 3, gfx.COLOR_YELLOW) -- lantern (always on the screen-right)
  gfx.pxs({ { x + 5 * s, y - 6 * s, gfx.COLOR_WHITE } })
end

local function draw_face(f)
  local P = {}
  for i, v in ipairs(f.v) do
    local sx, sy = project(v[1], v[2], v[3])
    P[i] = { rn(sx), rn(sy) }
  end
  local sh = 0.34 * (1 - math.max(0, f.n[1] * SUN[1] + f.n[2] * SUN[2] + f.n[3] * SUN[3]))
  local function tri(a, b, c, col, al)
    gfx.tri_fill(P[a][1], P[a][2], P[b][1], P[b][2], P[c][1], P[c][2], col, al)
  end
  tri(1, 2, 3, f.c)
  if #P == 4 then tri(1, 3, 4, f.c) end
  tri(1, 2, 3, gfx.COLOR_BLACK, sh)
  if #P == 4 then tri(1, 3, 4, gfx.COLOR_BLACK, sh) end

  if f.kind == "front" then -- door + window decals on the +z wall
    local function decal(u0, v0, u1, v1, col)
      local q = {}
      for i, uv in ipairs({ { u0, v0 }, { u1, v0 }, { u1, v1 }, { u0, v1 } }) do
        local sx, sy = project(HX0 + uv[1], uv[2], HZ1 + 0.2)
        q[i] = { rn(sx), rn(sy) }
      end
      gfx.tri_fill(q[1][1], q[1][2], q[2][1], q[2][2], q[3][1], q[3][2], col)
      gfx.tri_fill(q[1][1], q[1][2], q[3][1], q[3][2], q[4][1], q[4][2], col)
    end
    decal(30, 0, 38, 14, gfx.COLOR_BROWN)
    decal(10, 8, 17, 15, gfx.COLOR_YELLOW)
    decal(12, 10, 15, 13, gfx.COLOR_WHITE)
  end
end

local function collect()
  local ents, list = {}, {}
  local function bb(kind, wx, wz)
    local sx, sy, zc = project(wx, 0, wz)
    local e = { d = zc, kind = kind, x = rn(sx), y = rn(sy), s = FOCAL / zc, wx = wx, wz = wz }
    ents[#ents + 1] = e
    list[#list + 1] = e
  end
  for _, p in ipairs(TREES) do bb("tree", p[1], p[2]) end
  for _, p in ipairs(LAMPS) do bb("lamp", p[1], p[2]) end
  bb("fire", FIRE[1], FIRE[2])
  bb("crystal", CRYSTAL[1], CRYSTAL[2])
  bb("player", S.px, S.pz)
  local c = S.cam
  for _, f in ipairs(S.faces) do
    if f.n[1] * (c[1] - f.cx) + f.n[2] * (c[2] - f.cy) + f.n[3] * (c[3] - f.cz) > 0 then
      local _, _, zc = project(f.cx, f.cy, f.cz)
      list[#list + 1] = { d = zc, face = f }
    end
  end
  table.sort(list, function(a, b) return a.d > b.d end) -- far to near
  return ents, list
end

local function draw_flies() -- CPU fallback when compute is unavailable
  if S.mood == 3 then return end
  local rects = {}
  for _, f in ipairs(S.flies) do
    if math.sin(S.t * 2.0 + f.ph * 5) > -0.2 then
      local sx, sy = project(f.bx + math.sin(S.t * 0.3 + f.ph) * 18,
        f.by + math.sin(S.t * 0.5 + f.ph * 2) * 4, f.bz + math.cos(S.t * 0.4 + f.ph * 1.3) * 12)
      rects[#rects + 1] = { sx, sy, 2, 2, gfx.COLOR_WHITE }
    end
  end
  if #rects > 0 then gfx.rects_fill(rects) end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE) -- the void around the floating diorama
  draw_skirts()
  draw_ground()

  local ents, list = collect()
  draw_shadows(ents)
  for _, e in ipairs(list) do
    if e.face then draw_face(e.face) else DRAW[e.kind](e.x, e.y, e.s) end
  end

  if S.fx then fx_frame(math.min(dt, 1 / 30)) else draw_flies() end

  -- Lighting + glow uniforms for the post-process. World lights are projected
  -- here; radii scale with perspective; pools are squashed by the camera pitch.
  local mood = MOODS[S.mood]
  gfx.shader_uniform("u_res", { usagi.GAME_W, usagi.GAME_H })
  gfx.shader_uniform("u_flip", S.flip)
  gfx.shader_uniform("u_blur", S.tilt and 1.0 or 0.0)
  gfx.shader_uniform("u_bloom", S.bloom and 1.0 or 0.0)
  gfx.shader_uniform("u_squash", 0.5 + 0.5 * math.sin(S.pitch))
  local wet = S.rain and 0.8 or 1.0 -- rain darkens the sky a little
  local amb = mood.ambient
  gfx.shader_uniform("u_ambient", { amb[1] * wet, amb[2] * wet, amb[3] * wet })
  for i, l in ipairs(S.lights) do
    local sx, sy, zc = project(l.x, l.y * 0.5, l.z)
    gfx.shader_uniform("u_l" .. (i - 1), { sx, sy, l.r * FOCAL / math.max(zc, 10), l.i })
    gfx.shader_uniform("u_c" .. (i - 1), l.c)
  end

  -- Brief HUD (it goes through the post shader as well)
  if S.help > 0 then
    local a = math.min(1, S.help)
    gfx.text(string.format("%s  tilt:%s  bloom:%s  rain:%s", mood.name, S.tilt and "on" or "off",
      S.bloom and "on" or "off", S.rain and "on" or "off"), 4, 4, gfx.COLOR_WHITE, a)
    if S.fx_msg then gfx.text(S.fx_msg, 4, 14, gfx.COLOR_ORANGE, a) end
    gfx.text("L/R mouse: whirlwind / blast", 4, usagi.GAME_H - 32, gfx.COLOR_WHITE, a)
    gfx.text("Z mood  X dof  C bloom  V rain  F flip", 4, usagi.GAME_H - 22, gfx.COLOR_WHITE, a)
    gfx.text("move  Q/E spin  wheel zoom  mid-drag tilt", 4, usagi.GAME_H - 12, gfx.COLOR_WHITE, a)
  end
end
