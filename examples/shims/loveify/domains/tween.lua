-- === tween (stub) ===

-- tween module (STUB) ------------------------------------------------------
-- Engine-side subsystem shipped in runtime/tween.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `tween.*` parse and load here but values do not animate.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the scheduler for real (it is pure Lua - pump
-- tween.tick(dt) from love.update) is the recorded follow-up.

tween = {}
function tween.to(target, fields, opts) return nil end
function tween.stop(id) end
function tween.stop_all(target) end
function tween.count(target) return 0 end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "tween",
  install = function(S)
    S.tween = tween
    S.__domains.tween = tween
  end,
}
