-- name = 3D particle playground
-- game_id = com.usagiengine.particles3d
--
-- A 3D version of the gpu_particles galaxy. Particles live in 3D (x, y, z +
-- velocity) in an SSBO. ONE compute dispatch per frame integrates gravity,
-- applies an orbit camera and a perspective projection, and writes the
-- screen-space result into the (x, y, r, g, b, a) layout that
-- gfx.gpu_points_draw reads. ONE draw call renders everything.
--
-- Where the project goes:   main.lua
--                           data/compute/particles3d.cs
--
-- Controls:
--   Arrows / WASD      orbit the camera
--   Mouse wheel        zoom
--   Middle-drag        orbit with the mouse
--   Left mouse (hold)  attract particles   Right mouse (hold) repel them
--   BTN1 (Z)  cycle particle count   BTN2 (X)  square / circle points
--   BTN3 (C)  cycle preset: disc / sphere / gyro rings
--   BTN4 (V)  toggle auto-rotate     BTN5 (Q)  re-seed
--   BTN6 (E)  toggle CPU comparison layer (2.5k particles, same physics)
--
-- Without compute (macOS / web / Android / gles) it falls back to the CPU
-- layer, which does the same 3D projection in Lua and draws with gfx.pxs.

local PULL = 2000000       -- gravity constant: circular speed = sqrt(PULL / r)
local LOCAL_SIZE = 256     -- must match layout(local_size_x = ...)
local R = 90               -- galaxy radius in world units
local FOCAL = 260          -- perspective focal length (pixels)
local MOUSE_K = 0.6        -- attractor strength relative to PULL
local COUNTS = { 10000, 100000, 500000, 1000000, 5000000, 2000000 }
local PRESETS = { "disc", "sphere", "gyro" }
local CPU_N = 2500

local ok_ffi, ffi = pcall(require, "ffi")

-- Fill o[1..6] = x, y, z, vx, vy, vz for particle i of the given preset.
local function seed(preset, i, o)
  local a = math.random() * math.pi * 2
  if preset == 2 then -- sphere: slowly spinning cloud that collapses into a disc
    local u = math.random() * 2 - 1
    local s = math.sqrt(1 - u * u)
    local r = math.random() ^ (1 / 3) * R + 4
    local x, y, z = s * math.cos(a) * r, u * r, s * math.sin(a) * r
    local sp = math.sqrt(PULL / r) * 0.45
    local h = math.sqrt(x * x + z * z) + 1e-3
    o[1], o[2], o[3] = x, y, z
    o[4], o[5], o[6] = -z / h * sp, (math.random() - 0.5) * sp * 0.3, x / h * sp
    return
  end

  local r, thick
  if preset == 3 then
    r = (0.45 + 0.55 * math.random()) * R
    thick = 3
  else
    r = math.sqrt(math.random()) * R + 6
    thick = 14 * (1 - 0.6 * r / R)
  end
  local x = math.cos(a) * r
  local y = (math.random() + math.random() - 1) * thick * 0.5
  local z = math.sin(a) * r
  local sp = math.sqrt(PULL / r)
  local vx, vy, vz = -math.sin(a) * sp, (math.random() - 0.5) * sp * 0.02, math.cos(a) * sp

  if preset == 3 then -- gyro: three rings tilted 0 / 60 / 120 degrees about X
    local t = (i % 3) * math.pi / 3
    local c, sn = math.cos(t), math.sin(t)
    y, z = y * c - z * sn, y * sn + z * c
    vy, vz = vy * c - vz * sn, vy * sn + vz * c
  end
  o[1], o[2], o[3], o[4], o[5], o[6] = x, y, z, vx, vy, vz
end

-- Init blob: n * 6 little-endian f32. LuaJIT fills an FFI array; Lua 5.5
-- uses chunked string.pack (one giant vararg call would overflow the stack).
local function build_blob(n, preset)
  local o = {}
  if ok_ffi then
    local buf = ffi.new("float[?]", n * 6)
    for i = 0, n - 1 do
      seed(preset, i, o)
      for k = 1, 6 do buf[i * 6 + k - 1] = o[k] end
    end
    return ffi.string(buf, n * 24)
  end
  assert(string.pack, "need string.pack or the FFI library")
  local per, chunks = 4096, {}
  for base = 0, n - 1, per do
    local m = math.min(per, n - base)
    local args = {}
    for j = 0, m - 1 do
      seed(preset, base + j, o)
      for k = 1, 6 do args[#args + 1] = o[k] end
    end
    chunks[#chunks + 1] = string.pack("<" .. ("f"):rep(m * 6), table.unpack(args))
  end
  return table.concat(chunks)
end

local function build()
  local n = COUNTS[S.count_idx]
  S.count = n
  if S.prog == nil then
    S.prog = gfx.compute_load(usagi.read_text("compute/particles3d.cs"))
  end
  if S.state then gfx.ssbo_unload(S.state) end
  if S.body then gfx.ssbo_unload(S.body) end
  S.body = gfx.ssbo_create(n * 24, build_blob(n, S.preset), "stream")
  S.state = gfx.ssbo_create(n * 24, nil, "stream") -- written by the compute pass
  S.groups = math.ceil(n / LOCAL_SIZE)
end

local function seed_cpu()
  S.pts = {}
  local o = {}
  for i = 1, CPU_N do
    seed(S.preset, i, o)
    S.pts[i] = { o[1], o[2], o[3], o[4], o[5], o[6] }
  end
end

local function update_rot()
  S.rot = { math.sin(S.yaw), math.cos(S.yaw), math.sin(S.pitch), math.cos(S.pitch) }
end

-- Same projection as the shader (for the CPU layer).
local function project(x, y, z)
  local r = S.rot
  local x1 = x * r[2] + z * r[1]
  local z1 = -x * r[1] + z * r[2]
  local y2 = y * r[4] - z1 * r[3]
  local z2 = y * r[3] + z1 * r[4]
  local zv = z2 + S.dist
  return usagi.GAME_W / 2 + x1 / zv * FOCAL, usagi.GAME_H / 2 - y2 / zv * FOCAL, zv
end

-- World position of the mouse on the plane through the origin that faces
-- the camera (inverse of the camera rotation).
local function attractor_pos()
  local mx, my = input.mouse()
  local xv = (mx - usagi.GAME_W / 2) * S.dist / FOCAL
  local yv = -(my - usagi.GAME_H / 2) * S.dist / FOCAL
  local r = S.rot
  local y1 = yv * r[4]
  local z1 = -yv * r[3]
  return { xv * r[2] - z1 * r[1], y1, xv * r[1] + z1 * r[2] }
end

function _init()
  S = {
    yaw = 0.6, pitch = 0.5, dist = 320,
    auto = true, shape = 0, cpu_on = false,
    preset = 1, -- 1 = disc
    count_idx = 2,
    attr_k = 0, attr = { 0, 0, 0 },
    last_mx = 0, last_my = 0,
  }
  S.caps = gfx.gpu_caps()
  S.gpu_ok = S.caps.compute
  update_rot()
  if S.gpu_ok then build() end
  seed_cpu()
end

function _update(dt)
  dt = math.min(dt, 1 / 30)

  -- Camera
  if input.held(input.LEFT) then S.yaw = S.yaw - 1.6 * dt end
  if input.held(input.RIGHT) then S.yaw = S.yaw + 1.6 * dt end
  if input.held(input.UP) then S.pitch = S.pitch + 1.2 * dt end
  if input.held(input.DOWN) then S.pitch = S.pitch - 1.2 * dt end
  if S.auto then S.yaw = S.yaw + 0.12 * dt end

  local mx, my = input.mouse()
  if input.mouse_held(input.MOUSE_MIDDLE) then
    S.yaw = S.yaw + (mx - S.last_mx) * 0.012
    S.pitch = S.pitch + (my - S.last_my) * 0.012
  end
  S.last_mx, S.last_my = mx, my
  S.pitch = util.clamp(S.pitch, -1.45, 1.45)
  S.dist = util.clamp(S.dist - input.mouse_scroll() * 15, 140, 700)
  update_rot()

  -- Buttons
  if input.pressed(input.BTN1) and S.gpu_ok then
    S.count_idx = S.count_idx % #COUNTS + 1
    build()
  end
  if input.pressed(input.BTN2) then S.shape = 1 - S.shape end
  if input.pressed(input.BTN3) or input.pressed(input.BTN5) then
    if input.pressed(input.BTN3) then S.preset = S.preset % #PRESETS + 1 end
    if S.gpu_ok then build() end
    seed_cpu()
  end
  if input.pressed(input.BTN4) then S.auto = not S.auto end
  if input.pressed(input.BTN6) then S.cpu_on = not S.cpu_on end

  -- Mouse attractor
  S.attr_k = 0
  if input.mouse_over() then
    if input.mouse_held(input.MOUSE_LEFT) then S.attr_k = PULL * MOUSE_K end
    if input.mouse_held(input.MOUSE_RIGHT) then S.attr_k = -PULL * MOUSE_K end
  end
  S.attr = attractor_pos()

  -- CPU layer: same physics in plain Lua
  if S.cpu_on or not S.gpu_ok then
    local damp = math.exp(-0.03 * dt)
    for _, p in ipairs(S.pts) do
      local x, y, z, vx, vy, vz = p[1], p[2], p[3], p[4], p[5], p[6]
      local d2 = math.max(x * x + y * y + z * z, 150)
      local k = PULL / (d2 * math.sqrt(d2)) * dt
      vx, vy, vz = vx - x * k, vy - y * k, vz - z * k
      if S.attr_k ~= 0 then
        local ax, ay, az = S.attr[1] - x, S.attr[2] - y, S.attr[3] - z
        local a2 = ax * ax + ay * ay + az * az + 400
        local ka = S.attr_k / (a2 * math.sqrt(a2)) * dt
        vx, vy, vz = vx + ax * ka, vy + ay * ka, vz + az * ka
      end
      vx, vy, vz = vx * damp, vy * damp, vz * damp
      p[1], p[2], p[3] = x + vx * dt, y + vy * dt, z + vz * dt
      p[4], p[5], p[6] = vx, vy, vz
    end
  end
end

function _draw(dt)
  dt = math.min(dt, 1 / 30)
  gfx.clear(gfx.COLOR_BLACK)

  if S.gpu_ok then
    local p = S.prog
    gfx.compute_uniform(p, "u_screen", { usagi.GAME_W / 2, usagi.GAME_H / 2 })
    gfx.compute_uniform(p, "u_focal", FOCAL)
    gfx.compute_uniform(p, "u_dist", S.dist)
    gfx.compute_uniform(p, "u_rot", S.rot)
    gfx.compute_uniform(p, "u_pull", PULL)
    gfx.compute_uniform(p, "u_dt", dt)
    gfx.compute_uniform(p, "u_attr", S.attr)
    gfx.compute_uniform(p, "u_attr_k", S.attr_k)
    gfx.compute_uniform(p, "u_vmax", 350)
    gfx.compute_dispatch(p, S.groups, 1, 1, { S.state, S.body })
    gfx.gpu_points_draw(S.state, S.count, 1.5, S.shape)
  end

  if S.cpu_on or not S.gpu_ok then
    local entries = {}
    local near = S.dist - R
    for i, p in ipairs(S.pts) do
      local sx, sy, zv = project(p[1], p[2], p[3])
      if zv > 20 then
        local dn = util.clamp((zv - near) / (2 * R), 0, 1)
        entries[#entries + 1] = {
          sx, sy,
          S.gpu_ok and gfx.COLOR_YELLOW or (dn < 0.5 and gfx.COLOR_WHITE or gfx.COLOR_INDIGO),
          1 - dn * 0.65,
        }
      end
    end
    gfx.pxs(entries)
  end

  -- Cursor
  if input.mouse_over() then
    local mx, my = input.mouse()
    local c = S.attr_k > 0 and gfx.COLOR_GREEN or S.attr_k < 0 and gfx.COLOR_RED or gfx.COLOR_DARK_GRAY
    gfx.circ(mx, my, S.attr_k ~= 0 and 8 or 4, c)
  end

  -- HUD
  gfx.text("3D PARTICLE PLAYGROUND", 4, 4, gfx.COLOR_WHITE)
  if S.gpu_ok then
    gfx.text(string.format("%s - %d particles - 1 dispatch + 1 draw", PRESETS[S.preset], S.count),
      4, 14, gfx.COLOR_GREEN)
  else
    gfx.text("compute unavailable (" .. S.caps.backend .. ") - CPU layer only",
      4, 14, gfx.COLOR_ORANGE)
  end
  gfx.text("Z count  X shape  C preset  V spin  Q reseed  E CPU", 4, usagi.GAME_H - 20,
    gfx.COLOR_LIGHT_GRAY)
  gfx.text("arrows/mid-drag orbit  wheel zoom  L/R mouse pull/push", 4, usagi.GAME_H - 10,
    gfx.COLOR_LIGHT_GRAY)
end