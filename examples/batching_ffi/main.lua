-- name = batching_ffi
-- game_id = com.usagi.batching_ffi

-- batching_ffi: demonstrates the LuaJIT-only FFI draw-buffer path
-- (gfx.buffer + gfx.sspr_batch_buf) with a graceful fallback to the
-- table-backed gfx.sspr_batch on the lua55 flavor.
--
-- A field of bouncing sprites is fed to a single batched draw call each
-- frame. On LuaJIT the per-frame position writes are plain FFI stores into
-- engine-owned memory (zero Lua->Rust crossings per sprite); on lua55 the
-- same field goes through the flat positions table.

local N = 100000
local S = usagi.SPRITE_SIZE
local GRAVITY = 1200
local DAMPING = 0.9

local use_ffi = gfx.buffer ~= nil

function _init()
  State = {
    xs = {}, ys = {}, vx = {}, vy = {},
    n = N,
    bound_r = usagi.GAME_W - S,
    bound_b = usagi.GAME_H - S,
    t = 0,
  }
  for i = 1, N do
    State.xs[i] = math.random(0, usagi.GAME_W)
    State.ys[i] = math.random(0, usagi.GAME_H)
    State.vx[i] = (math.random() - 0.5) * 300
    State.vy[i] = (math.random() - 0.5) * 300
  end
  if use_ffi then
    -- 2 f32 slots per sprite; capacity is fixed for the buffer's lifetime,
    -- so the FFI pointer can be cached once.
    State.buf = gfx.buffer(N * 2)
    State.ptr = ffi.cast("float*", gfx.buffer_addr(State.buf))
  else
    State.positions = {}
  end
end

function _update(dt)
  State.t = State.t + dt
  local g = GRAVITY * dt
  local br, bb = State.bound_r, State.bound_b
  local dmp = DAMPING
  for i = 1, State.n do
    local vx = State.vx[i] + (math.random() - 0.5) * 4
    local vy = State.vy[i] + g
    local x = State.xs[i] + vx * dt
    local y = State.ys[i] + vy * dt
    if x < 0 then x = 0; vx = math.abs(vx) * dmp end
    if x > br then x = br; vx = -math.abs(vx) * dmp end
    if y < 0 then y = 0; vy = math.abs(vy) * dmp end
    if y > bb then y = bb; vy = -math.abs(vy) * dmp end
    State.xs[i], State.ys[i] = x, y
    State.vx[i], State.vy[i] = vx, vy
  end
end

function _draw(_)
  gfx.clear(gfx.COLOR_BLACK)
  if use_ffi then
    -- Zero-crossing path: JIT-compiled stores straight into engine memory.
    local p = State.ptr
    for i = 1, State.n do
      local k = (i - 1) * 2
      p[k] = math.floor(State.xs[i])
      p[k + 1] = math.floor(State.ys[i])
    end
    gfx.sspr_batch_buf(State.buf, State.n,
                       0, 0, S, S, S, S,
                       false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  else
    -- Table path: same scene through gfx.sspr_batch.
    local positions = State.positions
    for i = 1, State.n do
      local k = i * 2 - 1
      positions[k] = math.floor(State.xs[i])
      positions[k + 1] = math.floor(State.ys[i])
    end
    for k = State.n * 2 + 1, #positions do
      positions[k] = nil
    end
    gfx.sspr_batch(0, 0, S, S, positions, S, S,
                   false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  end
  gfx.text("batching_ffi: " .. (use_ffi and "FFI buffer" or "table path")
           .. " | bunnies: " .. State.n, 4, 4, gfx.COLOR_WHITE)
end
