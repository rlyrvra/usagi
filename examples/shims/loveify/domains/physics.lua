-- === physics (stub) ===

-- physics module (STUB) ----------------------------------------------------
-- Engine-side subsystem shipped in runtime/physics.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `physics.*` parse and load here but bodies never move.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs: worlds and bodies are inert tables that hold their shapes
-- (so rendering code works) while the solver itself no-ops. Porting the
-- solver for real (it is pure Lua - pump physics.tick(dt) from
-- love.update) is the recorded follow-up.

physics = {}
function physics.new(opts)
  return { bodies = {}, gravity = { x = 0, y = 300 }, accumulator = 0,
           fixed = 1 / 60, paused = false }
end
function physics.body(world, kind, shape, opts)
  local body = {}
  for k, v in pairs(shape or {}) do body[k] = v end
  body.kind = kind
  body.vx, body.vy = 0, 0
  body.bounciness = (opts and opts.bounciness) or 0
  body.friction = (opts and opts.friction) or 0
  body.layer = (opts and opts.layer) or "default"
  body.static = (opts and opts.static == true) or false
  body.mask = opts and opts.mask or nil
  world.bodies[#world.bodies + 1] = body
  return body
end
function physics.step(world, dt) end
function physics.collisions(world, body) return {} end
function physics.destroy(world) end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "physics",
  install = function(S)
    S.physics = physics
    S.__domains.physics = physics
  end,
}
