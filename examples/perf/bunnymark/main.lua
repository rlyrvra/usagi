-- name = bunnymark
-- game_id = com.usagi.bunnymark

-- bunnymark: stress test for sprite throughput. Spawn batches of bunnies
-- (sprite 1 from sprites.png) that fall and bounce, watch the framerate
-- dive. Adapted from the Playdate SDK bunnymark. Doubles as a subjective
-- testing ground for batched draw paths:
--   LuaJIT  -> FFI stores into gfx.buffer, gfx.sspr_batch_buf
--   lua55   -> string.pack blob into gfx.buffer via buf:pack,
--              gfx.sspr_batch_buf
--   no buf  -> flat positions table, gfx.sspr_batch
--   GPU     -> the same pairs packed into an SSBO, gfx.gpu_sspr_draw —
--              one draw call for the whole field, zero per-sprite vertex
--              work on the CPU (GL 4.3 desktop only; the sim is unchanged)
-- buf:put (one crossing per sprite) turned out slower than the table path
-- on lua55; buf:pack is the bulk analog. Set USE_FFI = false on LuaJIT to
-- compare against the pack fill.
--
-- Controls:
--   left/right       move the spawner crosshair
--   btn1 (Z / pad-A) spawn a batch  (held)
--   btn2 (X / pad-B) remove a batch (held)
--   btn3 (C / pad-X) toggle the GPU-drawn batch (GL 4.3 desktop only)

-- Set false to force the pack fill on LuaJIT and compare.
local USE_FFI = true

local SPAWN_Y = 16
local SPAWNER_SPEED = 240 -- px/s, dpad slide rate
local BATCH_SIZE = 15000
local MAX_BUNNIES = 600000 -- FFI buffer capacity bound (40 batches)
local BTN_COOLDOWN = 0.13 -- seconds between spawn ticks while held

-- string.pack takes its values as varargs; a chunk keeps the arg count well
-- under the Lua stack limit (~1M slots) while still collapsing the field
-- into ~60 crossings' worth of calls per frame instead of 600k.
local PACK_CHUNK = 10000
local PACK_FMT = "<" .. ("f"):rep(PACK_CHUNK * 2)

-- Physics: per-second units; original Playdate code was per-frame at 60fps.
local GRAVITY = 1800
local DAMPING = 0.85
local MIN_SPEED = 30
local INITIAL_VX_RANGE = 600 -- px/s, +/- this around 0
local INITIAL_VY_RANGE = 600 -- px/s, biased upward (see _init)
local BOUNCE_KICK_MIN = 180  -- px/s upward impulse on floor bounce
local BOUNCE_KICK_RANGE = 240

-- sprites.png is a 2-column × 1-row sheet of 16×16 cells; sprite 1 is the
-- top-left cell, i.e. source rect (0, 0, 16, 16). sspr_batch takes one
-- source rect reused across many destinations, which is exactly what we
-- need for a homogeneous bunny field.
local S = usagi.SPRITE_SIZE
local SPRITE_SX, SPRITE_SY = 0, 0

local function spawn_batch()
  local n = State.count + BATCH_SIZE
  if n > MAX_BUNNIES then n = MAX_BUNNIES end
  local x, y = State.spawner_x, SPAWN_Y
  for i = State.count + 1, n do
    State.bunnies[i] = {
      x = x,
      y = y,
      vx = (math.random() - 0.5) * INITIAL_VX_RANGE,
      vy = (math.random() - 0.8) * INITIAL_VY_RANGE,
    }
  end
  State.count = n
end

local function despawn_batch()
  local n = State.count - BATCH_SIZE
  if n < 0 then n = 0 end
  for i = State.count, n + 1, -1 do
    State.bunnies[i] = nil
  end
  State.count = n
end

function _init()
  State = {
    bunnies = {},
    count = 0,
    spawner_x = usagi.GAME_W / 2,
    cooldown = 0,
    bound_r = usagi.GAME_W - usagi.SPRITE_SIZE,
    bound_b = usagi.GAME_H - usagi.SPRITE_SIZE,
    fps = 0, -- EMA of 1/dt, updated in _update
  }
  -- Probe here, not at file scope: gfx is populated by the engine before
  -- _init runs, and LuaJIT-ness is gated on `ffi`. The old file-scope
  -- `gfx.buffer ~= nil` check never flipped on for either reason.
  State.use_buf = gfx.buffer ~= nil
  -- GPU-drawn batch support (GL 4.3 desktop): one SSBO of (x, y) pairs,
  -- one gpu_sspr_draw per frame. Toggleable at runtime with BTN3.
  State.gpu_available = gfx.gpu_caps().compute
  State.gpu_on = State.gpu_available
  if State.gpu_available then
    State.ssbo = gfx.ssbo_create(MAX_BUNNIES * 2 * 4, nil, "stream")
  end
  if State.use_buf then
    -- Capacity is fixed for the buffer's lifetime, so the pointer caches.
    State.buf = gfx.buffer(MAX_BUNNIES * 2)
    if USE_FFI and ffi ~= nil then
      State.ptr = ffi.cast("float*", gfx.buffer_addr(State.buf))
      State.mode = "FFI"
    else
      State.positions = {} -- flat f32-pair build table for buf:pack
      State.chunks = {}    -- reused per-frame string.pack chunk list
      State.mode = "pack"
    end
  else
    -- Persistent flat {x1, y1, x2, y2, ...} for gfx.sspr_batch.
    State.positions = {}
    State.mode = "table"
  end
  spawn_batch()
end

function _update(dt)
  if dt > 0 then State.fps = State.fps + (1 / dt - State.fps) * 0.1 end

  -- Slide spawner with left/right.
  local dx = 0
  if input.held(input.LEFT) then dx = dx - SPAWNER_SPEED * dt end
  if input.held(input.RIGHT) then dx = dx + SPAWNER_SPEED * dt end
  if dx ~= 0 then
    State.spawner_x = util.clamp(State.spawner_x + dx, 0, usagi.GAME_W)
  end

  -- Spawn / despawn while held, throttled by cooldown.
  if State.cooldown > 0 then
    State.cooldown = State.cooldown - dt
  elseif input.held(input.BTN1) then
    spawn_batch()
    State.cooldown = BTN_COOLDOWN
  elseif input.held(input.BTN2) then
    despawn_batch()
    State.cooldown = BTN_COOLDOWN
  end

  -- BTN3 flips who expands the quads: CPU vertex emission (sspr_batch*)
  -- or the GPU batch draw (one call for the whole field). The sim, the
  -- fill mechanics and the pair blob are identical either way.
  if input.pressed(input.BTN3) and State.gpu_available then
    State.gpu_on = not State.gpu_on
  end

  -- Localize for the hot loop.
  local g = GRAVITY * dt
  local br, bb = State.bound_r, State.bound_b
  local dmp = DAMPING
  local ms = MIN_SPEED
  local abs = math.abs
  local rnd = math.random
  local bs = State.bunnies

  for i = 1, State.count do
    local b = bs[i]
    local vx = b.vx
    local vy = b.vy + g
    local x = b.x + vx * dt
    local y = b.y + vy * dt

    if x < 0 then
      x = 0
      vx = abs(vx) * dmp
      if vx < ms then vx = ms end
    elseif x > br then
      x = br
      vx = -(abs(vx) * dmp)
      if vx > -ms then vx = -ms end
    end

    if y < 0 then
      y = 0
      vy = abs(vy) * dmp
      if vy < ms then vy = ms end
    elseif y > bb then
      y = bb
      vy = -(abs(vy) * dmp)
      if rnd() < 0.5 then
        vy = vy - (BOUNCE_KICK_MIN + rnd() * BOUNCE_KICK_RANGE)
      end
    end

    b.vx = vx
    b.vy = vy
    b.x = x
    b.y = y
  end
end

function _draw(_)
  gfx.clear(gfx.COLOR_BLACK)

  local bs = State.bunnies
  local n = State.count
  local floor = math.floor
  -- The packed (x, y) pair blob, kept when the GPU path is active: every
  -- fill mode already builds exactly the bytes an SSBO row needs.
  local blob = nil

  if State.use_buf then
    if State.mode == "FFI" then
      -- FFI path: JIT-compiled stores straight into engine memory.
      local p = State.ptr
      for i = 1, n do
        local b = bs[i]
        local k = (i - 1) * 2
        p[k] = floor(b.x)
        p[k + 1] = floor(b.y)
      end
      if State.gpu_on and n > 0 then
        blob = ffi.string(p, n * 8)
      end
    else -- "pack"
      -- buf:pack path: build f32 pairs in the flat table, string.pack in
      -- chunks, concat, one buf:pack crossing for the whole field. No
      -- per-sprite engine crossings, no stale-tail clear (explicit bounds).
      local parts = State.positions
      for i = 1, n do
        local b = bs[i]
        local k = i * 2 - 1
        parts[k] = floor(b.x)
        parts[k + 1] = floor(b.y)
      end
      local chunks, ci = State.chunks, 0
      for i = 1, n, PACK_CHUNK do
        local j = i + PACK_CHUNK - 1
        if j > n then j = n end
        local cnt = j - i + 1
        ci = ci + 1
        chunks[ci] = string.pack(
          cnt == PACK_CHUNK and PACK_FMT or "<" .. ("f"):rep(cnt * 2),
          table.unpack(parts, (i - 1) * 2 + 1, j * 2))
      end
      blob = table.concat(chunks, "", 1, ci)
      if not State.gpu_on then
        State.buf:put(blob)
      end
    end
    if n > 0 and not State.gpu_on then
      gfx.sspr_batch_buf(State.buf, n, SPRITE_SX, SPRITE_SY, S, S, S, S,
                         false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
    end
  else
    -- Table path: refill the first n pairs, clear any stale tail left
    -- over from a previous, larger frame (sspr_batch reads by #positions).
    local positions = State.positions
    for i = 1, n do
      local b = bs[i]
      local k = i * 2 - 1
      positions[k] = floor(b.x)
      positions[k + 1] = floor(b.y)
    end
    for k = n * 2 + 1, #positions do
      positions[k] = nil
    end
    if n > 0 then
      if State.gpu_on then
        -- Chunked pack (a single call with 600k varargs would overflow
        -- the Lua stack), then one SSBO upload.
        local chunks, ci = {}, 0
        for i = 1, n, PACK_CHUNK do
          local j = i + PACK_CHUNK - 1
          if j > n then j = n end
          local cnt = j - i + 1
          ci = ci + 1
          chunks[ci] = string.pack(
            cnt == PACK_CHUNK and PACK_FMT or "<" .. ("f"):rep(cnt * 2),
            table.unpack(positions, (i - 1) * 2 + 1, j * 2))
        end
        blob = table.concat(chunks, "", 1, ci)
      else
        gfx.sspr_batch(SPRITE_SX, SPRITE_SY, S, S, positions, S, S,
                       false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
      end
    end
  end

  -- GPU draw path: one SSBO upload + ONE draw call for the whole field —
  -- the CPU never expands a single quad.
  if State.gpu_on and n > 0 then
    gfx.ssbo_write(State.ssbo, 0, blob)
    gfx.gpu_sspr_draw(State.ssbo, n, SPRITE_SX, SPRITE_SY, S, S, S, S,
                      false, false, gfx.COLOR_TRUE_WHITE, 1.0)
  end

  -- Spawner crosshair on the horizontal track: one batched line list.
  local sx = floor(State.spawner_x)
  gfx.lines({
    { sx - 5, SPAWN_Y, sx + 5, SPAWN_Y, gfx.COLOR_WHITE },
    { sx, SPAWN_Y - 5, sx, SPAWN_Y + 5, gfx.COLOR_WHITE },
  })

  -- UI bars + text: one batched rect_fill list and one batched text list.
  gfx.rects_fill({
    { 0, 0, 40, 12, gfx.COLOR_WHITE },
    { 0, usagi.GAME_H - 14, 100, 14, gfx.COLOR_WHITE },
  })
  gfx.texts({
    { "Bunnies: " .. n .. " (" .. State.mode
        .. (State.gpu_on and "+GPU" or "") .. ") | "
        .. floor(State.fps) .. " fps",
      4, usagi.GAME_H - 12, gfx.COLOR_BLACK },
  })
end