-- name = GPU particles
-- game_id = com.usagiengine.gpu_particles
--
-- Million-particle galaxy on the GPU: ONE compute shader integrates the
-- motion, two SSBOs hold the state, and gfx.gpu_points_draw renders every
-- particle in ONE draw call. Per-frame CPU work is a handful of engine
-- crossings — no Lua loop over particles, no per-particle draw calls.
-- Reference: github.com/arceryz/raylib-gpu-particles (compute + vertex
-- pulling, the same construction, exposed through usagi's gfx API).
--
-- Platform behavior:
--   desktop Windows/Linux (GL 4.3) — the full million-particle sim.
--   macOS / Android / web / gles   — gfx.gpu_caps().compute is false; the
--   demo degrades to the CPU layer below (same physics, ~2.5k particles,
--   drawn with gfx.pxs) and says why on screen. That CPU layer is also what
--   the GPU path replaces, so the contrast is the point: BTN3 runs it next
--   to the GPU layer.
--
-- Controls:
--   BTN1 (Z / pad-A) cycle particle count: 10k -> 100k -> 1M
--   BTN2 (X / pad-B) toggle point shape: square / circle
--   BTN3 (C / pad-X) toggle the CPU comparison layer
--
-- USAGI_GPU_SMOKE=1 turns the demo into a headless self-test: it runs 40
-- frames, asserts the compute actually moved the particles (SSBO readback)
-- and that they rasterized (gfx.get_px), prints GPU-SMOKE lines, and quits.
-- Used by DEVELOPING.md's xvfb + llvmpipe recipe; harmless otherwise.

local PULL = 4000000 -- gravitational constant (px^3/s^2)
local LOCAL_SIZE = 256 -- must match layout(local_size_x = ...) in the shader

local COUNTS = { 10000, 500000, 1000000 }
local CPU_PARTICLES = 2500

local caps = nil
local gpu_ok = false

-- GPU state (nil until first build; rebuilt on count changes).
local prog, state, vel, count, groups
local mode = 0 -- 0 square, 1 circle
local count_idx = #COUNTS

-- CPU comparison layer (always allocated; drawn only when enabled).
local cpu = { t = 0, pts = {}, on = false }
for i = 1, CPU_PARTICLES do
  local a = math.random() * math.pi * 2
  local r = math.sqrt(math.random()) * 120
  cpu.pts[i] = { x = usagi.GAME_W / 2 + math.cos(a) * r,
                 y = usagi.GAME_H / 2 + math.sin(a) * r,
                 vx = -math.sin(a) * math.sqrt(PULL / r),
                 vy = math.cos(a) * math.sqrt(PULL / r) }
end

-- The init blobs are plain little-endian f32 runs. Lua 5.5 packs them with
-- string.pack (chunked: a single 6M-vararg string.pack call would overflow
-- the 1M-slot Lua stack); LuaJIT has no string.pack, so it fills an FFI
-- float array directly — the same split the bunnymark example uses for its
-- draw buffers. Both paths are plain VM work: zero engine crossings.
local ok_ffi, ffi = pcall(require, "ffi")
local has_pack = string.pack ~= nil

local function build_blobs(n)
  local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
  local R = math.min(cx, cy) * 0.92
  local function fill(i, out)
    local a = math.random() * math.pi * 2
    local r = math.sqrt(math.random()) * R + 4
    local x = cx + math.cos(a) * r
    local y = cy + math.sin(a) * r
    local speed = math.sqrt(PULL / r) -- orbital speed for the compute's pull
    local hot = 1 - math.min(r / R, 1)
    out.x, out.y, out.vx, out.vy = x, y, -math.sin(a) * speed, math.cos(a) * speed
    out.r = 0.55 + 0.45 * hot
    out.g = 0.55 + 0.35 * hot
    out.b = 0.45 + 0.55 * (1 - hot) -- cool rim, hot core
    out.a = 0.9
  end

  if ok_ffi then
    -- LuaJIT: one FFI array per blob, filled directly, stringed once.
    local st = ffi.new("float[?]", n * 6)
    local vl = ffi.new("float[?]", n * 2)
    local out = {}
    for i = 0, n - 1 do
      fill(i, out)
      st[i * 6 + 0], st[i * 6 + 1] = out.x, out.y
      st[i * 6 + 2], st[i * 6 + 3] = out.r, out.g
      st[i * 6 + 4], st[i * 6 + 5] = out.b, out.a
      vl[i * 2 + 0], vl[i * 2 + 1] = out.vx, out.vy
    end
    return ffi.string(st, n * 24), ffi.string(vl, n * 8)
  end

  -- Lua 5.5: chunked string.pack + table.concat (see the header note).
  assert(has_pack, "need string.pack or the FFI library to build the init blobs")
  local per = 4096
  local chunks, vchunks = {}, {}
  local out = {}
  for base = 0, n - 1, per do
    local m = math.min(per, n - base)
    local pack_fmt = "<" .. ("f"):rep(m * 6)
    local vpack_fmt = "<" .. ("f"):rep(m * 2)
    local args, vargs = {}, {}
    for j = 0, m - 1 do
      fill(base + j, out)
      args[#args + 1] = out.x
      args[#args + 1] = out.y
      args[#args + 1] = out.r
      args[#args + 1] = out.g
      args[#args + 1] = out.b
      args[#args + 1] = out.a
      vargs[#vargs + 1] = out.vx
      vargs[#vargs + 1] = out.vy
    end
    chunks[#chunks + 1] = string.pack(pack_fmt, table.unpack(args))
    vchunks[#vchunks + 1] = string.pack(vpack_fmt, table.unpack(vargs))
  end
  return table.concat(chunks), table.concat(vchunks)
end

local function build(n)
  count = n
  if prog == nil then
    prog = gfx.compute_load(usagi.read_text("compute/particles.cs"))
  end
  local state_blob, vel_blob = build_blobs(n)
  if state then gfx.ssbo_unload(state) end
  if vel then gfx.ssbo_unload(vel) end
  state = gfx.ssbo_create(n * 24, state_blob, "stream") -- 6 floats * 4 bytes
  vel = gfx.ssbo_create(n * 8, vel_blob, "stream")      -- 2 floats * 4 bytes
  groups = math.ceil(n / LOCAL_SIZE)
end

-- Smoke-test state (USAGI_GPU_SMOKE=1 only). Declared before _init, which
-- reads it during setup.
local smoke = { frames = 0, active = os.getenv("USAGI_GPU_SMOKE") == "1",
                read0 = nil, done = false }

-- Engine contract: gfx functions exist only from `_init` onward (the game's
-- top level runs before the session installs the draw APIs — only the gfx
-- color constants are there). So the whole GPU setup lives in _init.
function _init()
  caps = gfx.gpu_caps()
  gpu_ok = caps.compute
  if gpu_ok then
    -- The smoke run targets software GL (llvmpipe): 100k keeps frames fast.
    if smoke.active then
      count_idx = 2
    end
    build(COUNTS[count_idx])
  end
end

function _update(dt)
  cpu.t = cpu.t + dt
  if input.pressed(input.BTN1) and gpu_ok then
    count_idx = (count_idx % #COUNTS) + 1
    build(COUNTS[count_idx])
  end
  if input.pressed(input.BTN2) then
    mode = 1 - mode
  end
  if input.pressed(input.BTN3) then
    cpu.on = not cpu.on
  end

  -- CPU comparison layer: same physics, per-particle Lua work.
  if cpu.on or not gpu_ok then
    local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
    for _, p in ipairs(cpu.pts) do
      local dx, dy = cx - p.x, cy - p.y
      local d2 = math.max(dx * dx + dy * dy, 100)
      local inv = 1 / math.sqrt(d2)
      local a = PULL * inv * inv * dt
      p.vx = p.vx + dx * inv * a
      p.vy = p.vy + dy * inv * a
      local damp = math.exp(-0.05 * dt)
      p.vx, p.vy = p.vx * damp, p.vy * damp
      p.x = p.x + p.vx * dt
      p.y = p.y + p.vy * dt
    end
  end

  -- Smoke test: after 40 frames, read particle 0 back through the engine's
  -- CPU mirror of the SSBO and check it actually moved.
  if smoke.active and not smoke.done then
    smoke.frames = smoke.frames + 1
    -- get_px builds its snapshot at the end of the first frame that calls
    -- it, so latch from frame 1 for the frame-40 readback.
    gfx.get_px(0, 0)
    if smoke.frames == 10 and string.unpack then
      local bytes = gfx.ssbo_read(state, 8, 0) -- x, y of particle 0
      smoke.read0 = { string.unpack("<ff", bytes) }
    end
    if smoke.frames >= 40 then
      smoke.done = true
      if not string.unpack then
        print("GPU-SMOKE SKIP (readback decode needs lua55's string.unpack)")
        usagi.quit()
        return
      end
      local ok_compute, ok_draw = false, false
      if smoke.read0 then
        local bytes = gfx.ssbo_read(state, 8, 0)
        local x, y = string.unpack("<ff", bytes)
        local moved = (x - smoke.read0[1]) ^ 2 + (y - smoke.read0[2]) ^ 2
        ok_compute = moved > 0.01 -- the integrator ran: particle 0 moved
      end
      -- Rasterization probe: a dense scan for any non-background pixel the
      -- particles covered (the galaxy swirls, so fixed pixels aren't stable).
      local lit = 0
      for y = 0, usagi.GAME_H - 1, 3 do
        for x = 0, usagi.GAME_W - 1, 3 do
          local r, g, b = gfx.get_px(x, y)
          if r and not (r == 0 and g == 0 and b == 0) then
            lit = lit + 1
          end
        end
      end
      ok_draw = lit > 50 -- the HUD alone covers < 50 sampled pixels
      print(string.format(
        "GPU-SMOKE backend=%s gl=%s compute=%s count=%d compute_moved=%s rasterized=%s",
        caps.backend, caps.gl or "nil", tostring(caps.compute), count,
        tostring(ok_compute), tostring(ok_draw)))
      if ok_compute and ok_draw then
        print("GPU-SMOKE PASS")
      else
        print("GPU-SMOKE FAIL")
      end
      usagi.quit()
    end
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)

  if gpu_ok then
    gfx.compute_uniform(prog, "u_center",
      { usagi.GAME_W / 2, usagi.GAME_H / 2 })
    gfx.compute_uniform(prog, "u_pull", PULL)
    gfx.compute_uniform(prog, "u_dt", dt)
    gfx.compute_dispatch(prog, groups, 1, 1, { state, vel })
    gfx.gpu_points_draw(state, count, 2.0, mode)
  end

  if cpu.on or not gpu_ok then
    local entries = {}
    for i, p in ipairs(cpu.pts) do
      entries[i] = { p.x, p.y, gfx.COLOR_YELLOW }
    end
    gfx.pxs(entries)
  end

  -- HUD
  gfx.text("GPU PARTICLES", 4, 4, gfx.COLOR_WHITE)
  if gpu_ok then
    gfx.text(string.format("%d particles - 1 dispatch + 1 draw call / frame", count),
      4, 14, gfx.COLOR_GREEN)
    gfx.text(string.format("backend %s (gl %s)  workgroups %dx%dx1",
      caps.backend, caps.gl or "?", groups, LOCAL_SIZE), 4, 24, gfx.COLOR_GREEN)
  else
    gfx.text("compute unavailable on this backend (" .. caps.backend .. ")", 4, 14,
      gfx.COLOR_ORANGE)
    gfx.text("running the CPU comparison layer instead - see README.md", 4, 24,
      gfx.COLOR_ORANGE)
  end
  local b1 = input.mapping_for(input.BTN1) or "BTN1"
  local b2 = input.mapping_for(input.BTN2) or "BTN2"
  local b3 = input.mapping_for(input.BTN3) or "BTN3"
  gfx.text(string.format("%s count  %s shape  %s CPU layer (%s)", b1, b2, b3,
    cpu.on and "on" or "off"), 4, usagi.GAME_H - 10, gfx.COLOR_LIGHT_GRAY)
end
