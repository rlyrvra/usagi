-- name = GPU petri
-- game_id = com.usagiengine.gpu_petri
--
-- A reaction-diffusion garden that exists entirely inside the GPU: two SSBOs
-- hold a 320x180 Gray-Scott chemistry grid, and EVERY frame the game runs
-- a few reaction dispatches (ping-ponging the two buffers — the state never
-- touches the CPU) plus one present dispatch that colour-maps the state
-- straight into the engine's named image "board" through an image unit.
-- gfx.img("board") draws the result; Lua's whole per-frame job is ~30
-- engine crossings, painting coordinates and preset switches.
--
-- This is the "crazier" compute showcase: emergent chemistry (mitosis
-- patterns, coral, fingerprints, worms) that Lua could never iterate at
-- this grid size per frame, built only from the v2.3.0 GPU surface —
-- ssbo_create/write/read, compute_load/uniform/dispatch, image_bind/
-- image_unbind, and the engine's automatic inter-pass barriers.
--
-- Layout:  main.lua   data/compute/reaction.cs   data/compute/present.cs
--          sprites/board.png (the 320x180 present target)
--
-- Controls:
--   Arrows / WASD      not used; the chemistry runs itself
--   Mouse hold LEFT    paint fresh pattern (the brush seeds v cells)
--   Mouse hold RIGHT   erase (seeds u-only cells back to substrate)
--   BTN1 (Z) cycle preset: coral / mitosis / fingerprint / worms / waves
--   BTN2 (X) cycle palette: amber-on-indigo / jade / glacier / ember
--   BTN3 (C) toggle the white-hot core highlight
--   BTN4 (V) re-seed with random spots
--   BTN5 (Q) clear the dish (pure substrate)
--
-- Platform behavior:
--   desktop Windows/Linux (GL 4.3) — the full GPU chemistry.
--   macOS / Android / web / gles   — gfx.gpu_caps().compute is false; the
--   demo says so on screen (a CPU Gray-Scott at 60 fps on this grid is
--   exactly what the GPU path exists to make possible; there is no honest
--   CPU fallback worth rendering here).
--
-- USAGI_PETRI_SMOKE=1 turns the demo into a headless self-test: it runs a
-- fixed script (seed, paint at cell (40,40), let it grow), asserts the
-- compute actually wrote the state (SSBO readback), that the present pass
-- landed the painted corner where it belongs (pins the row mapping), and
-- that the pattern rasterized (gfx.get_px scan). Prints PETRI-SMOKE lines
-- and quits. Used by DEVELOPING.md's xvfb + llvmpipe recipe; harmless
-- otherwise.

local W = 320
local H = 180
local CELLS = W * H
local BYTES = CELLS * 8 -- 2 f32 per cell: u, v
local LOCAL_SIZE = 256  -- must match layout(local_size_x = ...) in both shaders

local STEPS = 8 -- reaction dispatches per frame (the chemistry's speed)

local PRESETS = {
  { name = "coral",       f = 0.0545, k = 0.0620 },
  { name = "mitosis",     f = 0.0367, k = 0.0649 },
  { name = "fingerprint", f = 0.0370, k = 0.0600 },
  { name = "worms",       f = 0.0780, k = 0.0610 },
  { name = "waves",       f = 0.0140, k = 0.0450 },
}

local PALETTES = {
  { a = { 0.050, 0.045, 0.115 }, b = { 0.160, 0.520, 0.470 }, c = { 1.000, 0.760, 0.350 } },
  { a = { 0.020, 0.060, 0.040 }, b = { 0.100, 0.450, 0.300 }, c = { 0.900, 0.980, 0.550 } },
  { a = { 0.030, 0.050, 0.100 }, b = { 0.250, 0.480, 0.620 }, c = { 0.950, 0.980, 1.000 } },
  { a = { 0.070, 0.030, 0.030 }, b = { 0.560, 0.180, 0.100 }, c = { 1.000, 0.850, 0.400 } },
}

-- Smoke state must exist before the first _update read; the top level runs
-- before _init and before any frame.
local smoke = {
  frames = 0,
  active = os.getenv("USAGI_PETRI_SMOKE") == "1",
  done = false,
}

local caps = nil
local gpu_ok = false

-- GPU state (nil until _init; rebuilt on preset change only for the seed).
local reaction, present, ssa, ssb, groups
local pal_idx, preset_idx = 1, 1
local hot = true
local brush = { x = -1, y = -1, r = 0 }

local ok_ffi, ffi = pcall(require, "ffi")
local has_pack = string.pack ~= nil

-- The substrate blob: u = 1.0 everywhere, v = 0 — except the optional seed
-- spots (used on preset switch and re-seed), which light small v disks the
-- diffusion then grows. Chunked string.pack on lua55 (one giant vararg call
-- would overflow the Lua stack); one FFI blob on LuaJIT.
local function build_blob(spots)
  if ok_ffi then
    local buf = ffi.new("float[?]", CELLS * 2)
    for i = 0, CELLS - 1 do
      buf[i * 2] = 1.0
    end
    for _, s in ipairs(spots or {}) do
      for dy = -s.r, s.r do
        for dx = -s.r, s.r do
          if dx * dx + dy * dy <= s.r * s.r then
            local x, y = s.x + dx, s.y + dy
            if x >= 0 and x < W and y >= 0 and y < H then
              local c = (y * W + x) * 2
              buf[c] = 0.35
              buf[c + 1] = 0.90
            end
          end
        end
      end
    end
    return ffi.string(buf, BYTES)
  end
  assert(has_pack, "need string.pack or the FFI library to pack the grid")
  local v = {}
  for _, s in ipairs(spots or {}) do
    v[#v + 1] = s
  end
  local per, chunks = 2048, {}
  for base = 0, CELLS - 1, per do
    local m = math.min(per, CELLS - base)
    local args = {}
    for i = 0, m - 1 do
      local c = base + i
      local x, y = c % W, math.floor(c / W)
      local u, val = 1.0, 0.0
      for _, s in ipairs(spots or {}) do
        local dx, dy = x - s.x, y - s.y
        if dx * dx + dy * dy <= s.r * s.r then
          u, val = 0.35, 0.90
        end
      end
      args[i * 2 + 1] = u
      args[i * 2 + 2] = val
    end
    chunks[#chunks + 1] = string.pack("<" .. ("f"):rep(m * 2), table.unpack(args, 1, m * 2))
  end
  return table.concat(chunks)
end

local function reseed(n_spots)
  local spots = {}
  if smoke.active then
    -- deterministic spots so the smoke probes known cells
    spots = { { x = 160, y = 90, r = 5 }, { x = 240, y = 60, r = 4 }, { x = 60, y = 140, r = 4 } }
  elseif n_spots and n_spots > 0 then
    for _ = 1, n_spots do
      spots[#spots + 1] = {
        x = math.random(10, W - 10),
        y = math.random(10, H - 10),
        r = math.random(2, 6),
      }
    end
  end
  gfx.ssbo_write(ssa, 0, build_blob(spots))
  gfx.ssbo_write(ssb, 0, build_blob(nil))
end

function _init()
  caps = gfx.gpu_caps()
  gpu_ok = caps.compute
  if not gpu_ok then
    return
  end
  if smoke.active then
    STEPS = 2 -- llvmpipe: keep the 60-frame script inside the timeout
  end
  reaction = gfx.compute_load(usagi.read_text("compute/reaction.cs"))
  present = gfx.compute_load(usagi.read_text("compute/present.cs"))
  ssa = gfx.ssbo_create(BYTES, nil, "stream")
  ssb = gfx.ssbo_create(BYTES, nil, "stream")
  groups = math.ceil(CELLS / LOCAL_SIZE)
  reseed(3)
end

function _update(dt)
  if input.pressed(input.BTN1) then
    preset_idx = preset_idx % #PRESETS + 1
    reseed(3)
  end
  if input.pressed(input.BTN2) then
    pal_idx = pal_idx % #PALETTES + 1
  end
  if input.pressed(input.BTN3) then
    hot = not hot
  end
  if input.pressed(input.BTN4) then
    reseed(6)
  end
  if input.pressed(input.BTN5) then
    reseed(0)
  end

  -- The brush in grid (= game pixel) coordinates; left seeds, right erases.
  -- mode: 0 off, 1 paint (seed pattern), 2 erase (back to substrate).
  local mx, my = input.mouse()
  brush.x, brush.y = math.floor(mx), math.floor(my)
  if input.mouse_over() and input.mouse_held(input.MOUSE_LEFT) then
    brush.r, brush.mode = 5, 1
  elseif input.mouse_over() and input.mouse_held(input.MOUSE_RIGHT) then
    brush.r, brush.mode = 7, 2
  else
    brush.r, brush.mode = 0, 0
  end

  -- Smoke script: paint a known corner at frames 25..35, decide at 60.
  if smoke.active and not smoke.done then
    smoke.frames = smoke.frames + 1
    gfx.get_px(0, 0) -- latch the snapshot early, mirroring gpu_particles
    if smoke.frames == 10 then
      -- early probe: the init seeds must be alive in the state AND on screen
      local bytes = gfx.ssbo_read(ssa, 8, (160 + 90 * W) * 8)
      local u, v = string.unpack("<ff", bytes)
      local r, g, b = gfx.get_px(160, 90)
      print(string.format("PETRI-DBG f10 cell(160,90) u=%.3f v=%.3f px=(%d,%d,%d)",
        u, v, r or -1, g or -1, b or -1))
      local r2, g2, b2 = gfx.get_px(160, 91)
      print(string.format("PETRI-DBG f10 px(160,91)=(%d,%d,%d)", r2 or -1, g2 or -1, b2 or -1))
    end
    if smoke.frames >= 25 and smoke.frames <= 35 then
      brush.x, brush.y, brush.r, brush.mode = 40, 40, 4, 1
    end
    if smoke.frames >= 60 then
      smoke.done = true
      -- 1. the compute wrote the state: cell (40,40) holds pattern v
      local ok_compute = false
      if has_pack then
        local bytes = gfx.ssbo_read(ssa, 8, (40 + 40 * W) * 8)
        local u, v = string.unpack("<ff", bytes)
        ok_compute = v > 0.05
        print(string.format("PETRI-SMOKE cell(40,40) u=%.3f v=%.3f", u, v))
      end
      -- 2. the present pass landed the painted corner where it belongs:
      -- amber pixels near (40,40), NOT near the mirrored corner (40,139)
      -- (both counts print either way, so the mapping is auditable).
      local near, far = 0, 0
      for y = 28, 52 do
        for x = 28, 52 do
          local r, g, b = gfx.get_px(x, y)
          if r >= 140 and g >= 90 and b <= 170 then
            near = near + 1
          end
        end
      end
      for y = 127, 151 do
        for x = 28, 52 do
          local r, g, b = gfx.get_px(x, y)
          if r >= 140 and g >= 90 and b <= 170 then
            far = far + 1
          end
        end
      end
      -- 3. the dish rasterized at all (some pattern spread over the frame)
      local lit = 0
      for y = 0, usagi.GAME_H - 1, 3 do
        for x = 0, usagi.GAME_W - 1, 3 do
          local r, g = gfx.get_px(x, y)
          if r and not (r == 0 and g == 0) then
            lit = lit + 1
          end
        end
      end
      print(string.format(
        "PETRI-SMOKE backend=%s gl=%s compute=%s steps=%d corner_near=%d corner_far=%d lit=%d",
        caps.backend, caps.gl or "nil", tostring(caps.compute), STEPS, near, far, lit))
      local ok_present = near > 10 and far <= 2
      local ok_draw = lit > 200
      if ok_compute and ok_present and ok_draw then
        print("PETRI-SMOKE PASS")
      else
        print("PETRI-SMOKE FAIL")
      end
      usagi.quit()
    end
  end
end

function _draw(_)
  gfx.clear(gfx.COLOR_BLACK)

  if gpu_ok then
    local preset = PRESETS[preset_idx]
    local pal = PALETTES[pal_idx]

    -- 1. the chemistry: STEPS reaction dispatches, ping-ponging the two
    -- buffers. Lua-side this is a handle swap; GPU-side the engine's
    -- barriers order every hop, so step N reads step N-1's writes.
    gfx.compute_uniform(reaction, "u_w", W)
    gfx.compute_uniform(reaction, "u_h", H)
    gfx.compute_uniform(reaction, "u_feed", preset.f)
    gfx.compute_uniform(reaction, "u_kill", preset.k)
    gfx.compute_uniform(reaction, "u_dt", 1.0)
    gfx.compute_uniform(reaction, "u_brush", { brush.x, brush.y, brush.r, brush.mode })
    for _ = 1, STEPS do
      gfx.compute_dispatch(reaction, groups, 1, 1, { ssa, ssb })
      ssa, ssb = ssb, ssa -- the ping-pong: never a copy, never a readback
    end

    -- 2. the present pass: state -> the named image, through image unit 0.
    gfx.image_bind("board", 0, "read_write")
    gfx.compute_uniform(present, "u_w", W)
    gfx.compute_uniform(present, "u_h", H)
    gfx.compute_uniform(present, "u_a", pal.a)
    gfx.compute_uniform(present, "u_b", pal.b)
    gfx.compute_uniform(present, "u_c", pal.c)
    gfx.compute_uniform(present, "u_hot", hot and 1 or 0)
    gfx.compute_dispatch(present, groups, 1, 1, { ssa })
    gfx.image_unbind(0)

    -- 3. draw it — gfx.img samples the image the compute just wrote.
    gfx.img("board", 0, 0)
  else
    gfx.text("GPU compute unavailable on this backend (" .. caps.backend .. ")",
      4, usagi.GAME_H / 2 - 10, gfx.COLOR_ORANGE)
    gfx.text("the petri dish needs GL 4.3 (desktop Windows/Linux)",
      4, usagi.GAME_H / 2 + 2, gfx.COLOR_ORANGE)
  end

  -- Cursor + HUD (drawn over the dish)
  if gpu_ok then
    if brush.r ~= 0 then
      gfx.circ(brush.x, brush.y, math.abs(brush.r), brush.r > 0 and gfx.COLOR_WHITE or gfx.COLOR_RED)
    end
    gfx.text("GPU PETRI", 4, 4, gfx.COLOR_WHITE)
    gfx.text(string.format("%s - %d steps/frame", PRESETS[preset_idx].name, STEPS),
      4, 14, gfx.COLOR_GREEN)
    gfx.text("L paint  R erase  Z preset  X palette  C hot  V seed  Q clear",
      4, usagi.GAME_H - 10, gfx.COLOR_LIGHT_GRAY)
  end
end
