---@meta
-- meta/physics.lua (v1.0)
-- usagi physics API stubs for lua-language-server.
-- Declarations only; never executed.

---Arcade rigid-body stepping on the engine's frame loop. Auto-ticked
---(seam order timer -> tween -> anim -> physics): every live, unpaused
---world steps with the same scaled dt the game receives — slow-mo slows
---bodies, hitstop and the pause menu freeze them. Shapes follow the
---util/spatial dialect: rects are `{ x, y, w, h }` (top-left + size),
---circles `{ x, y, r }` (center + radius); bodies are plain tables you
---can mutate between steps (x/y/vx/vy). Worlds live in game state and
---survive live reload; F5 resets everything.
physics = {}

---Creates a world: `{ bodies = {}, gravity = { x = 0, y = ... },
---accumulator = 0, fixed = 1/60, paused = false, broad = spatial grid }`.
---Plain data — mutate gravity/fixed/paused directly. Registers with the
---auto-tick. Options: `gravity_y` (default 300), `cell` (broad-phase
---cell size, default 64).
---@param opts table|nil  `{ gravity_y?, cell? }`
---@return table world
function physics.new(opts) end

---Creates a body and registers it with the world. `kind` is "rect"
---(shape top-left + size) or "circle" (center + radius). Options:
---`bounciness` (0, >= 0), `friction` (0, >= 0), `layer` ("default"),
---`static` (false — static bodies never move), `mask` (nil = all layers,
---or an array of layer names; the SELF body's mask gates the contact).
---Returns the body table (vx/vy = 0, module-stamped `id`).
---@param world table  from physics.new
---@param kind string  "rect" or "circle"
---@param shape table  `{ x, y, w, h }` or `{ x, y, r }`
---@param opts table|nil  `{ bounciness?, friction?, layer?, static?, mask? }`
---@return table body
function physics.body(world, kind, shape, opts) end

---Advances one world: accumulates `dt` and simulates in world.fixed
---slices (default 1/60). Omit dt to advance exactly one slice (manual
---pumping). With config.fixed_update set the seam passes the fixed step
---and the accumulator is a pass-through. A manual call runs even when
---world.paused (the seam skips paused worlds).
---@param world table  from physics.new
---@param dt number|nil  game seconds (default world.fixed)
function physics.step(world, dt) end

---The contacts recorded for `body` THIS slice: dense array of
---`{ other = body, nx = .., ny = .. }` (the push direction on `body`).
---Cleared at the start of the next slice. Copies out — treat as
---read-only. Errors when the body does not belong to the world.
---@param world table
---@param body table  a body of this world
---@return table contacts
function physics.collisions(world, body) end

---Tears a world down: removes every body from the spatial grid and the
---world from the auto-tick registry. Idempotent. Drop your reference
---after destroy.
---@param world table
function physics.destroy(world) end
