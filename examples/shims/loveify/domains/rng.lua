-- === rng (stub) ===

-- rng module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/rng.lua. Pure Lua, but it uses
-- the 5.2+ bitwise operator syntax (`<<`, `>>`, `&`, `~`), which the shim's
-- LuaJIT target only exposes as the bit.* library (no operator syntax
-- without the 52compat build), so a verbatim port is not free. Per the
-- documented no-op policy this entry exists so `usagi loveify` output
-- runs; porting the stream through bit.* (same xoshiro128** semantics)
-- is the recorded follow-up.

rng = {}
function rng.new(seed) return { s1 = seed or 0, s2 = 0, s3 = 0, s4 = 0 } end
function rng.next(r) return 0 end
function rng.int(r, a, b) return a end
function rng.pick(r, t) return t and t[1] end
function rng.shuffle(r, t) return t end
function rng.state(r) return "" end
function rng.set_state(r, s) end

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
