-- runtime/rng.lua (v1.0) — seeded PRNG streams with save/restore.
--
-- Global `rng`, no `require` needed. NOT auto-ticked: pull-based, like
-- spatial — a stream costs nothing per frame unless you draw from it.
--
--   local r = rng.new(1234)      -- fixed seed: identical run every time
--   local r = rng.new()          -- nil: os.time() seed, fresh per run
--   r:next()                     -- float in [0, 1)
--   r:int(a, b)                  -- integer in [a, b], inclusive
--   r:pick(t)                    -- element of dense array t (nil if empty)
--   r:shuffle(t)                 -- in-place Fisher-Yates, returns t
--   local s = r:state()          -- opaque string; save it for replays
--   r:set_state(s)               -- restore (malformed = catchable error)
--
-- Contract (locked, docs/0003 P2.8):
-- - xoshiro128**: four 32-bit state words, scrambler rotl(s * 5, 7) * 9.
--   The all-zero state is the one stuck state — new() and set_state()
--   both refuse it, so a stream never silently dies.
-- - One 32-bit seed expands through splitmix32 to fill the four words,
--   so neighboring seeds give unrelated streams (no "seed + 1 looks
--   like seed" artifacts).
-- - `math.random` stays untouched: the engine's auto-seeded global keeps
--   its own sequence and an rng never reseeds or draws from it. Seeded
--   gameplay and unseeded engine FX never fight over one stream.
-- - state()/set_state() is the replay seam: save the string at a run's
--   start (or a boss room's), restore it, and the identical sequence
--   replays bit-for-bit on both Lua flavors.
-- - Streams are plain data (four numeric fields, no closures): keep them
--   in game state — they survive live reload and dump/save cleanly.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local rng = {}

local TWO32 = 0x100000000

local function err(fn_name, arg, expected, got)
  error(
    string.format("rng.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
    3
  )
end

local function check_num(fn_name, arg, v)
  if type(v) ~= "number" then
    err(fn_name, arg, "a number", type(v))
  end
  if v ~= v or v == math.huge or v == -math.huge then
    err(fn_name, arg, "a finite number", tostring(v))
  end
end

-- Shape check shared by every method: an object from rng.new (plain
-- table of four numbers; the metatable carries the methods).
local function check_rng(fn_name, arg_idx, r)
  if
    type(r) ~= "table"
    or type(r.s1) ~= "number"
    or type(r.s2) ~= "number"
    or type(r.s3) ~= "number"
    or type(r.s4) ~= "number"
  then
    err(fn_name, arg_idx, "an rng (rng.new)", type(r))
  end
end

-- 32-bit left rotate, per the locked design: ((x << n) | (x >> (32-n)))
-- & 0xFFFFFFFF. Exact on both flavors for operands already under 2^32:
-- Lua 5.4 shifts 64-bit integers (the OR's high bits mask off), and
-- LuaJIT's shift operators truncate operands to 32 bits before
-- shifting. An operand over 2^32 would leak high bits through the
-- right-shift term into the OR — callers mask first (rng.next masks
-- the scrambler's product, which is what the C uint32 multiply does).
local function rotl(x, n)
  return ((x << n) | (x >> (32 - n))) & 0xFFFFFFFF
end

-- (a * b) mod 2^32 via 16-bit halves. Needed because LuaJIT numbers
-- are doubles: a direct 32x32-bit multiply can exceed 2^53 and round,
-- which would make LuaJIT and Lua 5.4 streams diverge. Every partial
-- product below stays under 2^48, so both flavors are exact.
local function mul32(a, b)
  local a_lo = a % 0x10000
  local a_hi = math.floor(a / 0x10000)
  local lo = (a_lo * b) % TWO32
  local hi = ((a_hi * b) % 0x10000) * 0x10000
  return (lo + hi) % TWO32
end

-- splitmix32: pulls the next mixed word out of a running 32-bit
-- counter. Returns the word and the advanced counter.
local function splitmix32(state)
  state = (state + 0x9E3779B9) % TWO32
  local z = (state ~ (state >> 16)) % TWO32
  z = mul32(z, 0x21F0AAAB)
  z = (z ~ (z >> 15)) % TWO32
  z = mul32(z, 0x735A2D97)
  z = (z ~ (z >> 15)) % TWO32
  return z, state
end

-- Streams share one metatable; the object stays plain data (four
-- numbers, no closures) and `r:next()` resolves through __index.
local MT = { __index = rng }

---Creates a PRNG stream. `seed` is a 32-bit integer; nil seeds from
---`os.time()` at call time (a fresh sequence per run). Same seed, same
---sequence, on every platform and both Lua flavors.
---@param seed number|nil  32-bit integer seed; nil = os.time()
---@return table r  the stream (plain data; methods ride the metatable)
function rng.new(seed)
  if seed == nil then
    seed = os.time()
  end
  check_num("new", 1, seed)
  if seed % 1 ~= 0 then
    err("new", 1, "an integer seed", tostring(seed))
  end
  local mix = seed % TWO32
  local s1, s2, s3, s4
  s1, mix = splitmix32(mix)
  s2, mix = splitmix32(mix)
  s3, mix = splitmix32(mix)
  s4, mix = splitmix32(mix)
  if s1 == 0 and s2 == 0 and s3 == 0 and s4 == 0 then
    -- The one stuck state: nudge deterministically instead of dying.
    s1 = 0x9E3779B9
  end
  return setmetatable({ s1 = s1, s2 = s2, s3 = s3, s4 = s4 }, MT)
end

---Next float in [0, 1).
---@param r table  from rng.new
---@return number
function rng.next(r)
  check_rng("next", 1, r)
  local s1, s2, s3, s4 = r.s1, r.s2, r.s3, r.s4
  -- Scrambler reads word 2 (Lua's s2) before the state update. The
  -- product masks to 32 bits BEFORE rotl: that is what the C uint32
  -- multiply does, and rotl's one-mask-at-the-end form is only exact
  -- for operands already under 2^32 (an unmasked product's high bits
  -- would leak through the right-shift term into the OR).
  local raw = (rotl((s2 * 5) % TWO32, 7) * 9) % TWO32
  local t = (s2 << 9) % TWO32
  s3 = (s3 ~ s1) % TWO32
  s4 = (s4 ~ s2) % TWO32
  s2 = (s2 ~ s3) % TWO32
  s1 = (s1 ~ s4) % TWO32
  s3 = (s3 ~ t) % TWO32
  s4 = rotl(s4, 11) % TWO32
  r.s1, r.s2, r.s3, r.s4 = s1, s2, s3, s4
  return raw / TWO32
end

---Integer in [a, b], inclusive. Draw order is stable: args validate
---before the stream advances.
---@param r table  from rng.new
---@param a number  low bound (integer)
---@param b number  high bound (integer, >= a)
---@return number
function rng.int(r, a, b)
  check_rng("int", 1, r)
  check_num("int", 2, a)
  check_num("int", 3, b)
  if a % 1 ~= 0 or b % 1 ~= 0 then
    err("int", "a/b", "integers", tostring(a) .. ", " .. tostring(b))
  end
  if b < a then
    error("rng.int: a must be <= b, got " .. tostring(a) .. ".." .. tostring(b), 3)
  end
  -- floor(next() * range) is exact (no float rounding) for ranges up
  -- to 2^21 wide: next() carries 32 mantissa bits, and game-scale
  -- ranges keep the product under double's 53-bit mantissa.
  return a + math.floor(r:next() * (b - a + 1))
end

---Random element of the dense array `t`; nil when t is empty.
---@param r table  from rng.new
---@param t table  dense array
---@return any
function rng.pick(r, t)
  check_rng("pick", 1, r)
  if type(t) ~= "table" then
    err("pick", 2, "a table", type(t))
  end
  local n = #t
  if n == 0 then
    return nil
  end
  return t[rng.int(r, 1, n)]
end

---In-place Fisher-Yates shuffle of the dense array `t`; returns t.
---@param r table  from rng.new
---@param t table  dense array
---@return table t
function rng.shuffle(r, t)
  check_rng("shuffle", 1, r)
  if type(t) ~= "table" then
    err("shuffle", 2, "a table", type(t))
  end
  for i = #t, 2, -1 do
    local j = rng.int(r, 1, i)
    t[i], t[j] = t[j], t[i]
  end
  return t
end

---Opaque state string (32 hex digits). Save it for replays and tests;
---`set_state` restores it bit-for-bit.
---@param r table  from rng.new
---@return string
function rng.state(r)
  check_rng("state", 1, r)
  return string.format("%08x%08x%08x%08x", r.s1, r.s2, r.s3, r.s4)
end

---Restores a state string from `rng.state()`. A malformed string is a
---catchable error naming the rule; the all-zero state is refused (the
---one stuck state).
---@param r table  from rng.new
---@param s string  32 hex digits
function rng.set_state(r, s)
  check_rng("set_state", 1, r)
  if type(s) ~= "string" or #s ~= 32 or not s:match("^%x+$") then
    err("set_state", 2, "a 32-hex-digit state string (from rng.state)", type(s))
  end
  local w1 = tonumber(s:sub(1, 8), 16)
  local w2 = tonumber(s:sub(9, 16), 16)
  local w3 = tonumber(s:sub(17, 24), 16)
  local w4 = tonumber(s:sub(25, 32), 16)
  if w1 == 0 and w2 == 0 and w3 == 0 and w4 == 0 then
    error("rng.set_state: all-zero state refused (the one stuck state)", 3)
  end
  r.s1, r.s2, r.s3, r.s4 = w1, w2, w3, w4
end

-- Pull-based: no tick registration. The seam stays timer -> tween -> anim
-- (stream draws happen in game code, wherever the game wants them).

return rng
