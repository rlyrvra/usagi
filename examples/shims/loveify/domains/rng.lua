-- === rng (ported) ===

-- rng module (PORTED) -------------------------------------------------------
-- Seeded PRNG streams (xoshiro128**), ported from runtime/rng.lua (242
-- lines) with ONE documented transform: the runtime file's Lua 5.2+
-- bitwise OPERATOR syntax (`&`, `|`, `~`, `<<`, `>>`) does not exist on
-- the shim's LuaJIT target, so every operator use is rewritten as a call
-- into the compat layer (lib/compat.lua as lib.compat: compat.band /
-- compat.bor / compat.bxor / compat.lshift / compat.rshift — checked;
-- compat.bnot exists too but rng never uses it). Pull-based like spatial:
-- no tick, no per-frame cost unless the game draws from a stream.
--
-- BIT-EXACTNESS of the rewrite (the locked docs/0003 P2.8 contract):
-- - The shim targets LuaJIT, where compat resolves to the bit.* library:
--   32-bit SIGNED results. bit32 (5.2) / the pure-Lua fallback are
--   unsigned; Lua 5.3+ compat calls are 64-bit operators. The runtime's
--   expressions already normalize with `% TWO32` after every op, and that
--   normalization maps ANY 32-bit pattern — signed or unsigned
--   representation — onto the same canonical word in [0, 2^32): for a
--   word u, the signed form is u - 2^32, and (u - 2^32) mod 2^32 == u.
-- - Left shifts: for operands < 2^32 (every operand here — all state
--   words are normalized words by construction), compat.lshift's 32-bit
--   wraparound equals the engine's 64-bit `<<` followed by `% TWO32`,
--   because both compute (a * 2^n) mod 2^32. Right shifts of non-negative
--   words < 2^32 are identical. band/bor/bxor are bit patterns:
--   representation-independent once normalized.
-- - The engine flavors only diverge on inputs >= 2^32, which the locked
--   contract already excludes (mul32 exists precisely to keep every
--   partial product exact and under 2^32). Same seed, same sequence, on
--   the shim (LuaJIT) and both engine flavors.
--
-- -- 0113 note: operator -> compat.<op> rewrites are marked inline below.

-- ---- verbatim from runtime/rng.lua (v1.0) except the marked bit-op
-- ---- rewrites --------------------------------------------------------------

local rng = {}

local TWO32 = 0x100000000

-- shim: the compat layer (lib/compat.lua — the packer always includes it;
-- init.lua and core.lua both require it as a safety net before domains
-- load). The ops bind ONCE at load; a missing layer surfaces as a clear
-- error at FIRST USE (a stream draw), not as a poisoned domain load.
local compat_ok, compat = pcall(require, "lib.compat")
local bxor, band, bor, lshift, rshift
if compat_ok and type(compat) == "table" and compat.band ~= nil then
  bxor = compat.bxor
  band = compat.band
  bor = compat.bor
  lshift = compat.lshift
  rshift = compat.rshift
else
  local function _missing()
    error("rng requires lib/compat.lua packed (the shim packer always includes it)", 0)
  end
  bxor, band, bor = _missing, _missing, _missing
  lshift, rshift = _missing, _missing
end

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
-- 0113 note: `<<`, `>>`, `|`, `&` operators -> compat.lshift / rshift /
-- bor / band rewritten for LuaJIT (the trailing band keeps the runtime's
-- mask; the `% TWO32` at the call sites re-normalizes the signed result).
local function rotl(x, n)
  return band(bor(lshift(x, n), rshift(x, 32 - n)), 0xFFFFFFFF)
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
-- 0113 note: `~` / `>>` operators -> compat.bxor / rshift rewritten for
-- LuaJIT; the runtime's `% TWO32` normalizations stay on every line.
local function splitmix32(state)
  state = (state + 0x9E3779B9) % TWO32
  local z = (bxor(state, rshift(state, 16))) % TWO32
  z = mul32(z, 0x21F0AAAB)
  z = (bxor(z, rshift(z, 15))) % TWO32
  z = mul32(z, 0x735A2D97)
  z = (bxor(z, rshift(z, 15))) % TWO32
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
  -- 0113 note: `(s2 << 9)`, `~`, and the rotl internals are compat calls
  -- now; every line keeps the runtime's `% TWO32` so the signed (LuaJIT
  -- bit.*) and unsigned (bit32 / pure-Lua) results land on the same word.
  local raw = (rotl((s2 * 5) % TWO32, 7) * 9) % TWO32
  local t = (lshift(s2, 9)) % TWO32
  s3 = (bxor(s3, s1)) % TWO32
  s4 = (bxor(s4, s2)) % TWO32
  s2 = (bxor(s2, s3)) % TWO32
  s1 = (bxor(s1, s4)) % TWO32
  s3 = (bxor(s3, t)) % TWO32
  s4 = (rotl(s4, 11)) % TWO32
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
-- shim note: pull-based under the shim too — no timer_tick-style global,
-- no core wiring. Nothing to pump.

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "rng",
  install = function(S)
    S.rng = rng
    S.__domains.rng = rng
  end,
}
