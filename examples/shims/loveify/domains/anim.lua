-- === anim (stub) ===

-- anim module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/anim.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `anim.*` parse and load here but machines do not advance.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the machines for real (pure Lua - pump
-- anim.tick(dt) from love.update) is the recorded follow-up.

anim = {}
function anim.new_machine(defs) return { clips = defs or {} } end
function anim.auto(machine) end
function anim.halt(machine) end
function anim.play(machine, name, owner) end
function anim.update(machine, dt) end
function anim.frame(machine) return nil end
function anim.done(machine) return false end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "anim",
  install = function(S)
    S.anim = anim
    S.__domains.anim = anim
  end,
}
