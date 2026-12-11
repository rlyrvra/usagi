-- name = Dandelion GPU
-- game_id = com.usagiengine.dandelion_gpu

-- A particle system drawn ENTIRELY on the GPU: the simulation stays in Lua
-- (dandelion's chunk-evaluated properties are Lua code, so the sim cannot
-- leave the VM), but every drawn primitive goes out as a packed SSBO row
-- and ONE draw call per primitive kind — no per-particle gfx crossings.
-- This is the offload shape for the real dandelion particle library: its
-- backend batcher (lib/gfx_batch.lua) funnels B.px / B.circ_fill /
-- B.tri_fill / ... into the same gfx batch calls these GPU draws mirror,
-- so moving a dandelion game to this path changes the draw plumbing, not
-- the particle definitions.
--
-- The draw calls are the engine's GPU batch family:
--   gfx.gpu_pxs_draw          <- gfx.pxs entries       {x, y, c, a}
--   gfx.gpu_lines_draw        <- gfx.lines entries     {x1, y1, x2, y2, c, a}
--   gfx.gpu_rects_fill_draw   <- gfx.rects_fill        {x, y, w, h, c, a}
--   gfx.gpu_circs_fill_draw   <- gfx.circs_fill        {x, y, r, c, a}
--   gfx.gpu_tris_fill_draw    <- gfx.tris_fill         {x1,y1,x2,y2,x3,y3,c,a}
-- The SSBO row is the Lua batch entry flattened to floats — the same
-- palette slots, the same alpha multiplier, the same rounding — so the CPU
-- fallback below produces functionally the same picture by feeding the gfx
-- batch calls the same fields. Toggle backends and compare.
--
-- Platform behavior:
--   desktop Windows/Linux (GL 4.3) — the GPU path, ~24k live particles in
--     five one-call batches per frame.
--   macOS / Android / web / gles — gfx.gpu_caps().compute is false; the
--     demo runs the CPU path (the same sim, batched through gfx.pxs /
--     gfx.lines / ...) and says why on screen.
--
-- Controls:
--   BTN1 (Z / pad-A) cycle emission rate: 2k -> 8k -> 20k particles/s
--   BTN2 (X / pad-B) toggle draw backend: GPU / CPU (GL 4.3 only)
--   BTN3 (C / pad-X) overlay the CPU layer next to the active backend
--
-- USAGI_DANDELION_SMOKE=1 turns the demo into a headless self-test: frames
-- 1..20 run the default (GPU) backend, frames 21..40 run the CPU batch path
-- on the same staging rows — the sync proof. It asserts particles are alive,
-- BOTH backends rasterized (gfx.get_px scans) and the LINES family
-- specifically rasterized on both legs — the generic non-black scan cannot
-- catch a family that draws nothing (one silent family just means fewer lit
-- pixels, still way over the threshold), so the line leg counts pixels in
-- the line streaks' palette blue (41,173,255 at full alpha, dimmer as they
-- fade) that no other species or HUD color produces. Prints DANDELION-SMOKE
-- lines, and quits. Used by DEVELOPING.md's xvfb + llvmpipe recipe; harmless
-- otherwise.

local POOL_CAP = 30000
local RATES = { 2000, 8000, 20000 }

-- Species: the shape recipe per particle. `kind` names the primitive kind
-- (== the GPU batch + staging bucket); `rows` says how many primitive rows
-- one particle of this species contributes (dandelion's rotated rectangle
-- fans two tri_fill calls, so the paper species emits two tri rows).
local SPECIES = {
  { kind = "px",   rows = 1 }, -- sparks: fast, gravity, cool with age
  { kind = "circ", rows = 1 }, -- orbs: slow rise, breathing radius
  { kind = "tri",  rows = 1 }, -- shards: spin, shrink
  { kind = "line", rows = 1 }, -- streaks: velocity-aligned
  { kind = "tri",  rows = 2 }, -- paper: rotated rect as a two-triangle fan
  { kind = "rect", rows = 1 }, -- notes: axis-aligned confetti strips
}

-- Per-kind staging, in the GPU row layout (flat floats, one row per
-- primitive). The sim appends one row per live particle per frame.
local STRIDES = { px = 4, line = 6, rect = 6, circ = 5, tri = 8 }
local KIND_ORDER = { "px", "line", "tri", "circ", "rect" }
local STAGE = {}
for kind, stride in pairs(STRIDES) do
  STAGE[kind] = { n = 0, stride = stride, f = {} }
end

-- The particle pool: struct-of-arrays, the layout the sim iterates.
local P = {
  x = {}, y = {}, vx = {}, vy = {},
  age = {}, life = {}, seed = {}, species = {},
  spin = {}, -- per-particle spin (shards rotate, paper wobbles)
}
local alive = 0

-- Engine-facing tables built in _init (the gfx functions exist only from
-- there; only the color constants are present at top level).
local PAL, GPU_DRAW, CPU_DRAW

-- Smoke state must exist before the first _update read; the top level runs
-- before _init and before any frame.
local smoke = {
  frames = 0,
  active = os.getenv("USAGI_DANDELION_SMOKE") == "1",
  done = false,
  lit_gpu = nil,
  lines_gpu = nil,
}

local spawn_acc = 0
local rate_idx = 2
local caps = nil
local gpu_ok = false
local gpu_on = false
local backend = "CPU"
local overlay = false
local fps = 60.0

-- Row packing, CPU-side: rows are already flat f32 tables, so LuaJIT fills
-- an FFI float array and strings it once, and lua55 packs in chunks (a
-- single string.pack call with 1M varargs would overflow the Lua stack) —
-- the same split the gpu_particles and bunnymark examples run.
local ok_ffi, ffi = pcall(require, "ffi")
local has_pack = string.pack ~= nil

local function pack_rows(st)
  local floats = st.n * st.stride
  if floats == 0 then return nil end
  if ok_ffi then
    local arr = ffi.new("float[?]", floats)
    for k = 1, floats do
      arr[k - 1] = st.f[k]
    end
    return ffi.string(arr, floats * 4)
  end
  assert(has_pack, "need string.pack or the FFI library to pack GPU rows")
  local per = 4096
  local chunks = {}
  local base = 1
  while base <= floats do
    local last = math.min(base + per - 1, floats)
    local m = last - base + 1
    chunks[#chunks + 1] = string.pack("<" .. ("f"):rep(m),
      table.unpack(st.f, base, last))
    base = last + 1
  end
  return table.concat(chunks)
end

-- The smoke's rasterization probe: a dense non-black scan, the same check
-- gpu_particles runs.
local function smoke_lit()
  local lit = 0
  for yy = 0, usagi.GAME_H - 1, 3 do
    for xx = 0, usagi.GAME_W - 1, 3 do
      local r, gg = gfx.get_px(xx, yy)
      if r and not (r == 0 and gg == 0) then
        lit = lit + 1
      end
    end
  end
  return lit
end

-- The line-family probe: counts pixels in the streak color's blue (the
-- pico-8 palette blue (41,173,255) scaled by the alpha fade). Only the
-- line species draws blue; the HUD (white/gray/green/orange), the other
-- species, and the dark-blue indigo (29,43,83 — blue channel 83 < 90) all
-- fail the test, so a positive count is lines, and only lines. A scan
-- stride of 2 keeps a 1px line catchable without scanning every pixel.
local function smoke_lines()
  local lit = 0
  for yy = 0, usagi.GAME_H - 1, 2 do
    for xx = 0, usagi.GAME_W - 1, 2 do
      local r, gg, bb = gfx.get_px(xx, yy)
      if bb and bb >= 90 and bb > r * 1.8 and bb > gg then
        lit = lit + 1
      end
    end
  end
  return lit
end

-- The one per-particle record builder: writes the GPU row (== the Lua
-- batch entry flattened) for a particle into its kind's staging table.
-- Every branch mirrors the matching dandelion shape branch: color is a
-- palette slot, alpha is the 0..1 multiplier, geometry matches the CPU
-- call's argument order exactly.
local function record(i)
  local s = SPECIES[P.species[i]]
  local st = STAGE[s.kind]
  local t = P.age[i] / P.life[i] -- 0..1 lifetime progress
  local fade = 1.0 - t           -- alpha fades out over life
  local seed = P.seed[i]
  local x, y = P.x[i], P.y[i]

  if s.kind == "px" then
    -- Sparks: yellow near birth, red near death (slot shift by age).
    local slot = (t < 0.35) and PAL.YELLOW or (t < 0.7 and PAL.ORANGE or PAL.RED)
    local row = st.n * 4
    st.f[row + 1] = x
    st.f[row + 2] = y
    st.f[row + 3] = slot
    st.f[row + 4] = fade
    st.n = st.n + 1
  elseif s.kind == "circ" then
    -- Orbs: radius breathes with a seed-offset sine; peach with alpha fade.
    local r = 2.0 + 2.5 * (0.5 + 0.5 * math.sin((P.age[i] + seed) * 7.0))
    local row = st.n * 5
    st.f[row + 1] = x
    st.f[row + 2] = y
    st.f[row + 3] = r
    st.f[row + 4] = PAL.PEACH
    st.f[row + 5] = 0.25 + 0.75 * fade
    st.n = st.n + 1
  elseif s.kind == "tri" and s.rows == 1 then
    -- Shards: an equilateral triangle of size `size`, rotated by the
    -- particle's spin — the same vertex math dandelion's triangle shape
    -- runs (verts at 120-degree steps), then ONE tri_fill row.
    local size = 7.0 * (1.0 - t) + 1.5
    local rot = P.spin[i] * P.age[i]
    local c1, s1 = math.cos(rot), math.sin(rot)
    local c2, s2 = math.cos(rot + 2.0943951), math.sin(rot + 2.0943951)
    local c3, s3 = math.cos(rot + 4.1887902), math.sin(rot + 4.1887902)
    local row = st.n * 8
    st.f[row + 1] = x + c1 * size
    st.f[row + 2] = y + s1 * size
    st.f[row + 3] = x + c2 * size
    st.f[row + 4] = y + s2 * size
    st.f[row + 5] = x + c3 * size
    st.f[row + 6] = y + s3 * size
    st.f[row + 7] = PAL.GREEN
    st.f[row + 8] = fade
    st.n = st.n + 1
  elseif s.kind == "tri" then
    -- Paper: a small rect rotating around its center, emitted as dandelion
    -- emits a rotated rectangle — two tri_fill rows (the quad's fan).
    local w = 5.0 * (1.0 - 0.5 * t)
    local rot = P.spin[i] * P.age[i]
    local c, sn = math.cos(rot), math.sin(rot)
    local function corner(dx, dy)
      return x + dx * c - dy * sn, y + dx * sn + dy * c
    end
    local x1, y1 = corner(-w, -w)
    local x2, y2 = corner(w, -w)
    local x3, y3 = corner(w, w)
    local x4, y4 = corner(-w, w)
    local slot = (seed % 2.0 < 1.0) and PAL.PINK or PAL.ORANGE
    local row = st.n * 8
    st.f[row + 1] = x1
    st.f[row + 2] = y1
    st.f[row + 3] = x2
    st.f[row + 4] = y2
    st.f[row + 5] = x3
    st.f[row + 6] = y3
    st.f[row + 7] = slot
    st.f[row + 8] = fade
    st.n = st.n + 1
    row = st.n * 8
    st.f[row + 1] = x1
    st.f[row + 2] = y1
    st.f[row + 3] = x3
    st.f[row + 4] = y3
    st.f[row + 5] = x4
    st.f[row + 6] = y4
    st.f[row + 7] = slot
    st.f[row + 8] = fade
    st.n = st.n + 1
  elseif s.kind == "line" then
    -- Streaks: velocity-aligned segment, half a body length back.
    local vx, vy = P.vx[i], P.vy[i]
    local len = 0.045
    local row = st.n * 6
    st.f[row + 1] = x - vx * len
    st.f[row + 2] = y - vy * len
    st.f[row + 3] = x
    st.f[row + 4] = y
    st.f[row + 5] = PAL.BLUE
    st.f[row + 6] = fade
    st.n = st.n + 1
  else
    -- Notes: axis-aligned confetti strips.
    local w = 2.0 + 4.0 * (seed % 1.0)
    local row = st.n * 6
    st.f[row + 1] = x
    st.f[row + 2] = y
    st.f[row + 3] = w
    st.f[row + 4] = 2.0
    st.f[row + 5] = PAL.PINK
    st.f[row + 6] = fade
    st.n = st.n + 1
  end
end

-- The emitter: one burst from the screen's lower third, radial cone up.
local function spawn()
  if alive >= POOL_CAP then return end
  alive = alive + 1
  local i = alive
  P.x[i] = usagi.GAME_W / 2 + (math.random() - 0.5) * 12.0
  P.y[i] = usagi.GAME_H * 0.62 + (math.random() - 0.5) * 12.0
  local a = math.random() * math.pi * 2
  local speed = 60.0 + math.random() * 220.0
  P.vx[i] = math.cos(a) * speed
  P.vy[i] = math.sin(a) * speed - 140.0
  P.age[i] = 0.0
  P.life[i] = 0.7 + math.random() * 0.9
  P.seed[i] = math.random() * 1000.0
  P.species[i] = math.random(1, #SPECIES)
  P.spin[i] = (math.random() - 0.5) * 6.0
end

function _init()
  PAL = {
    YELLOW = gfx.COLOR_YELLOW, ORANGE = gfx.COLOR_ORANGE, RED = gfx.COLOR_RED,
    PEACH = gfx.COLOR_PEACH, GREEN = gfx.COLOR_GREEN, BLUE = gfx.COLOR_BLUE,
    PINK = gfx.COLOR_PINK, WHITE = gfx.COLOR_WHITE,
    GRAY = gfx.COLOR_LIGHT_GRAY,
  }
  GPU_DRAW = {
    px = gfx.gpu_pxs_draw,
    line = gfx.gpu_lines_draw,
    tri = gfx.gpu_tris_fill_draw,
    circ = gfx.gpu_circs_fill_draw,
    rect = gfx.gpu_rects_fill_draw,
  }
  CPU_DRAW = {
    px = gfx.pxs,
    line = gfx.lines,
    tri = gfx.tris_fill,
    circ = gfx.circs_fill,
    rect = gfx.rects_fill,
  }
  local caps_probe = gfx.gpu_caps()
  caps = caps_probe
  gpu_ok = caps.compute
  gpu_on = gpu_ok
  backend = gpu_on and "GPU" or "CPU"
  if gpu_ok then
    -- One SSBO per kind, built once. The tri bucket can hold two rows per
    -- particle (the paper fan); the others one. Rows rewrite from offset 0
    -- every frame — "stream" is the honest usage hint.
    for _, kind in ipairs(KIND_ORDER) do
      local rows_cap = (kind == "tri") and POOL_CAP * 2 or POOL_CAP
      STAGE[kind].ssbo = gfx.ssbo_create(rows_cap * STRIDES[kind] * 4, nil, "stream")
    end
  end
end

function _update(dt)
  fps = fps + ((1.0 / math.max(dt, 1e-4)) - fps) * 0.1
  if input.pressed(input.BTN1) then
    rate_idx = (rate_idx % #RATES) + 1
  end
  if input.pressed(input.BTN2) and gpu_ok then
    gpu_on = not gpu_on
    backend = gpu_on and "GPU" or "CPU"
  end
  if input.pressed(input.BTN3) then
    overlay = not overlay
  end

  -- Spawn budget: fractional leftovers accumulate (dandelion spawns by
  -- rate * dt too).
  spawn_acc = spawn_acc + RATES[rate_idx] * dt
  while spawn_acc >= 1.0 do
    spawn_acc = spawn_acc - 1.0
    spawn()
  end

  -- Sim: age, kill, move. Compaction is swap-with-last (deletion is a
  -- move — the pool stays dense, no nil holes).
  local g = 420.0 * dt
  local drag = math.exp(-0.6 * dt)
  local i = 1
  while i <= alive do
    local age = P.age[i] + dt
    if age >= P.life[i] then
      local last = alive
      P.x[i] = P.x[last]
      P.y[i] = P.y[last]
      P.vx[i] = P.vx[last]
      P.vy[i] = P.vy[last]
      P.age[i] = P.age[last]
      P.life[i] = P.life[last]
      P.seed[i] = P.seed[last]
      P.species[i] = P.species[last]
      P.spin[i] = P.spin[last]
      alive = alive - 1
      -- Do not advance i: the swapped-in particle needs its update.
    else
      P.age[i] = age
      local kind = SPECIES[P.species[i]].kind
      local my_g = (kind == "circ") and -g * 0.35 or g
      local my_drag = (kind == "rect") and math.exp(-1.4 * dt) or drag
      P.vy[i] = (P.vy[i] + my_g) * my_drag
      P.vx[i] = P.vx[i] * my_drag
      P.x[i] = P.x[i] + P.vx[i] * dt
      P.y[i] = P.y[i] + P.vy[i] * dt
      i = i + 1
    end
  end

  -- Smoke: frames 1..20 run the default backend, 21..40 run the CPU batch
  -- path — the sync proof: the SAME staging rows rasterize through both.
  -- On compute-less targets every frame is CPU anyway and the GPU leg is
  -- skipped. After frame 40, probe the frame and quit.
  if smoke.active and not smoke.done then
    smoke.frames = smoke.frames + 1
    gfx.get_px(0, 0) -- latch the snapshot early, mirroring gpu_particles
    if smoke.frames == 20 and gpu_ok and gpu_on then
      smoke.lit_gpu = smoke_lit()
      smoke.lines_gpu = smoke_lines()
      gpu_on = false
      backend = "CPU"
    end
    if smoke.frames >= 40 then
      smoke.done = true
      local lit_cpu = smoke_lit()
      local lines_cpu = smoke_lines()
      local ok_alive = alive > 100
      local ok_cpu = lit_cpu > 50
      local ok_gpu = (not gpu_ok) or (smoke.lit_gpu or 0) > 50
      -- The lines probe: the CPU leg must always draw its streaks, and the
      -- GPU leg must match (this is the regression gate for the family that
      -- used to rasterize nothing).
      local ok_lines = lines_cpu > 10
        and ((not gpu_ok) or (smoke.lines_gpu or 0) > 10)
      print(string.format(
        "DANDELION-SMOKE backend=%s gl=%s compute=%s alive=%d lit_gpu=%s lit_cpu=%d lines_gpu=%s lines_cpu=%d rate=%d",
        caps.backend, caps.gl or "nil", tostring(caps.compute), alive,
        smoke.lit_gpu and tostring(smoke.lit_gpu) or "n/a", lit_cpu,
        smoke.lines_gpu and tostring(smoke.lines_gpu) or "n/a", lines_cpu,
        RATES[rate_idx]))
      if ok_alive and ok_cpu and ok_gpu and ok_lines then
        print("DANDELION-SMOKE PASS")
      else
        print("DANDELION-SMOKE FAIL")
      end
      usagi.quit()
    end
  end
end

-- Draws the staged rows through the ACTIVE backend. Both backends consume
-- the SAME staging rows, so the picture is identical by construction; the
-- difference is only who expands them.
local function draw_rows()
  if gpu_on and gpu_ok then
    -- GPU: one ssbo_write + one draw call per kind. Nothing per particle
    -- crosses the engine boundary.
    for _, kind in ipairs(KIND_ORDER) do
      local st = STAGE[kind]
      if st.n > 0 then
        gfx.ssbo_write(st.ssbo, 0, pack_rows(st))
        GPU_DRAW[kind](st.ssbo, st.n)
      end
    end
  else
    -- CPU: the same rows reboxed into the gfx batch tables — this is the
    -- real per-particle cost the GPU path removes.
    for _, kind in ipairs(KIND_ORDER) do
      local st = STAGE[kind]
      if st.n > 0 then
        local entries = {}
        local stride = st.stride
        for e = 1, st.n do
          local row = (e - 1) * stride
          local entry = {}
          for k = 1, stride do
            entry[k] = st.f[row + k]
          end
          entries[e] = entry
        end
        CPU_DRAW[kind](entries)
      end
    end
  end
end

function _draw(_)
  -- Stage: reset the row counters and clear the stale tail (deletion is a
  -- move: refill from 1, nil whatever a previous bigger frame left), then
  -- one record per live particle.
  for _, st in pairs(STAGE) do
    for k = st.n * st.stride, 1, -1 do
      st.f[k] = nil
    end
    st.n = 0
  end
  for i = 1, alive do
    record(i)
  end

  gfx.clear(gfx.COLOR_BLACK)
  draw_rows()

  if overlay then
    -- Draw the CPU layer a second time from the same rows. With the GPU
    -- backend active the overlay lands on top of the same picture; with
    -- the CPU backend active the rows draw twice (a cheap visual proof
    -- the staging feeds both paths identically).
    local keep = gpu_on
    gpu_on = false
    draw_rows()
    gpu_on = keep
  end

  -- HUD
  gfx.text("DANDELION GPU", 4, 4, gfx.COLOR_WHITE)
  gfx.text(string.format("%d alive - %d emit/s - backend %s", alive,
    RATES[rate_idx], backend), 4, 14,
    gpu_ok and gfx.COLOR_GREEN or gfx.COLOR_ORANGE)
  if gpu_ok then
    gfx.text("5 batch kinds - 1 draw call per kind - 0 per-particle crossings",
      4, 24, gfx.COLOR_GREEN)
  else
    gfx.text("GPU batch draws unavailable on this backend", 4, 24,
      gfx.COLOR_ORANGE)
  end
  local b1 = input.mapping_for(input.BTN1) or "BTN1"
  local b2 = input.mapping_for(input.BTN2) or "BTN2"
  local b3 = input.mapping_for(input.BTN3) or "BTN3"
  gfx.text(string.format("%s rate  %s backend (%s)  %s CPU overlay (%s)", b1,
    b2, backend, b3, overlay and "on" or "off"), 4, usagi.GAME_H - 10,
    gfx.COLOR_LIGHT_GRAY)
end
