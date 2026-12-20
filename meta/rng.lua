---@meta
-- meta/rng.lua (v1.0)
-- usagi rng API stubs for lua-language-server.
-- Declarations only; never executed.

---Seeded PRNG streams, separate from `math.random` (which stays
---untouched). `rng.new(seed?)` returns a xoshiro128** stream: a fixed
---seed gives reproducible runs, nil seeds from `os.time()`. `r:state()`
---/ `r:set_state(s)` save and restore a stream bit-for-bit for replays
---and tests. Streams are plain data (four numeric fields, no closures):
---keep them in game state; they survive live reload, F5 resets them.
---Methods ride the metatable, so `r:next()` and `rng.next(r)` are the
---same call.
rng = {}

---Creates a PRNG stream. `seed` is a 32-bit integer; nil seeds from
---`os.time()` at call time (fresh sequence per run). Same seed, same
---sequence, on every platform and both Lua flavors.
---@param seed number|nil  32-bit integer seed; nil = os.time()
---@return table r  the stream (plain data: fields s1..s4)
function rng.new(seed) end

---Next float in [0, 1).
---@param r table  from rng.new
---@return number
function rng.next(r) end

---Integer in [a, b], inclusive. Args validate before the stream
---advances; a > b errors naming the rule.
---@param r table  from rng.new
---@param a number  low bound (integer)
---@param b number  high bound (integer, >= a)
---@return number
function rng.int(r, a, b) end

---Random element of the dense array `t`; nil when t is empty.
---@param r table  from rng.new
---@param t table  dense array
---@return any
function rng.pick(r, t) end

---In-place Fisher-Yates shuffle of the dense array `t`; returns t.
---@param r table  from rng.new
---@param t table  dense array
---@return table t
function rng.shuffle(r, t) end

---Opaque state string (32 hex digits). Save it for replays; restore
---with `rng.set_state` for a bit-identical continuation.
---@param r table  from rng.new
---@return string
function rng.state(r) end

---Restores a state string from `rng.state()`. A malformed string is a
---catchable error naming the rule; the all-zero state is refused (the
---one stuck state of the generator).
---@param r table  from rng.new
---@param s string  32 hex digits
function rng.set_state(r, s) end
