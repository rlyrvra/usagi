-- physics — arcade rigid-body stepping on the engine's frame loop.
--
-- Global `physics`, no `require` needed. AUTO-TICKED: the module self-
-- registers into the subsystem seam right after `anim` (order: timer ->
-- tween -> anim -> physics) and steps every live, unpaused world each
-- frame with the same scaled dt the game receives — slow-mo slows bodies,
-- hitstop and the pause menu freeze them. Games can also pump a world by
-- hand (`physics.step(world, dt)`); a manual step is an explicit request
-- and runs even while the world is paused for the seam.
--
--   local world = physics.new({ gravity_y = 300 })
--   local floor = physics.body(world, "rect",
--     { x = 0, y = 200, w = 320, h = 20 }, { static = true, layer = "world" })
--   local ball = physics.body(world, "circle",
--     { x = 40, y = 20, r = 6 }, { bounciness = 0.8 })
--   ball.vx = 120                       -- mutate freely between steps
--   for _, hit in ipairs(physics.collisions(world, ball)) do ... end
--   physics.destroy(world)              -- scene over: drop from the tick
--
-- Shapes follow the util/spatial dialect EXACTLY: rects are {x, y, w, h}
-- top-left + size, circles are {x, y, r} center + radius — body tables
-- double as spatial query shapes and util overlap args. Bodies are plain
-- tables (dumpable): the shape fields, vx/vy, bounciness, friction,
-- layer, static, mask, and a module-stamped `id` (creation order).
--
-- Contract (locked, docs/0003 P2.5):
-- - Fixed step: the world accumulates scaled dt and simulates in
--   world.fixed (default 1/60) slices, so behavior is frame-rate
--   independent. When the project sets config.fixed_update the seam
--   passes the fixed step as dt and the accumulator is a pass-through —
--   dt == fixed triggers exactly one inner slice, no double accumulator.
--   A long frame catches up in slices (bounded work: dt / fixed steps).
-- - Per inner slice: integrate gravity into velocity, move, refresh the
--   broad-phase grid (dynamic bodies only — static ones never move), then
--   discover contacts: spatial.query per dynamic body (broad phase),
--   util.*_overlap on the CURRENT shapes (narrow-phase gate), the
--   minimum-translation axis on top (the mouse_physics positional solver
--   generalized to rects and circles). Velocity response applies per
--   contact: the normal component reflects times bounciness, the
--   tangential component scales by (1 - friction). Two dynamic bodies
--   split the push half/half and each responds off the other (arcade
--   rules: no mass, no momentum conservation).
-- - Positional passes repeat up to 8 iterations, then best-effort rest:
--   a pathological wedge may rest slightly overlapping (documented, not
--   a bug). Contacts are discovered once per slice on the post-integration
--   shapes; cascades a push creates settle over the following slices.
-- - Layers are strings. Contact allowed iff other.layer is in body.mask
--   when mask is an array of strings; nil mask = collides with all
--   layers. The rule reads the SELF body's mask only — mask both ways to
--   isolate a pair. Only dynamic bodies initiate contacts, so only they
--   accumulate reports.
-- - Collisions report: physics.collisions(world, body) returns a dense
--   array of { other = body, nx = .., ny = .. } recorded THIS slice
--   (nx, ny = the direction THIS body was pushed), copied out (treat as
--   read-only), cleared at the start of the next slice.
-- - Registry: worlds live in a PLAIN ARRAY; physics.destroy(world)
--   removes its bodies from the spatial grid and the world from the
--   registry (table.remove). Deliberately not a weak-keyed table: weak
--   iteration order is undefined and determinism beats GC elegance —
--   worlds are few and explicit teardown is honest. Drop your reference
--   after destroy; the game owns the table.
--
-- Reload behavior: worlds and bodies are plain game data — they survive
-- live reload, and the seam keeps ticking them (module identity keeps
-- the registry). F5 resets everything.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local physics = {}

local P = { worlds = {}, next_id = 1 }

local function err(fn_name, arg, expected, got)
  error(
    string.format("physics.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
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

local function check_world(fn_name, arg_idx, w)
  if type(w) ~= "table" or type(w.bodies) ~= "table" or type(w.broad) ~= "table" then
    err(fn_name, arg_idx, "a world (physics.new)", type(w))
  end
end

local function check_body(fn_name, arg_idx, b)
  if type(b) ~= "table" or b.id == nil then
    err(fn_name, arg_idx, "a body (physics.body)", type(b))
  end
end

---Creates a physics world: `{ bodies = {}, gravity = { x = 0, y = ... },
---accumulator = 0, fixed = 1/60, paused = false, broad = spatial grid }`.
---Plain data — mutate gravity/fixed/paused directly. Registers with the
---auto-tick (see physics.destroy to unregister). Options: `gravity_y`
---(default 300), `cell` (broad-phase cell size, default 64).
---@param opts table|nil  `{ gravity_y?, cell? }`
---@return table world
function physics.new(opts)
  if opts ~= nil and type(opts) ~= "table" then
    err("new", 1, "a table or nil", type(opts))
  end
  local gravity_y = 300
  local cell = 64
  if opts then
    if opts.gravity_y ~= nil then
      check_num("new", "opts.gravity_y", opts.gravity_y)
      gravity_y = opts.gravity_y
    end
    if opts.cell ~= nil then
      check_num("new", "opts.cell", opts.cell)
      if opts.cell <= 0 then
        error("physics.new: opts.cell must be > 0, got " .. tostring(opts.cell), 3)
      end
      cell = opts.cell
    end
  end
  local world = {
    bodies = {},
    gravity = { x = 0, y = gravity_y },
    accumulator = 0,
    fixed = 1 / 60,
    paused = false,
    broad = spatial.new(cell, cell),
  }
  P.worlds[#P.worlds + 1] = world
  return world
end

---Creates a body and registers it with the world (dense array + the
---world's spatial grid). `kind` is "rect" (shape {x, y, w, h}, top-left +
---size) or "circle" (shape {x, y, r}, center + radius). Options:
---`bounciness` (0, >= 0 — restitution on contact), `friction` (0, >= 0 —
---scales the tangential component per contact), `layer` ("default"),
---`static` (false — static bodies never integrate), `mask` (nil = collides
---with all layers, or an array of layer names). Returns the body table
---(vx/vy start at 0; `id` is module-stamped).
---@param world table  from physics.new
---@param kind string  "rect" or "circle"
---@param shape table  `{ x, y, w, h }` or `{ x, y, r }`
---@param opts table|nil  `{ bounciness?, friction?, layer?, static?, mask? }`
---@return table body
function physics.body(world, kind, shape, opts)
  check_world("body", 1, world)
  if kind ~= "rect" and kind ~= "circle" then
    error('physics.body: arg 2 must be "rect" or "circle", got ' .. tostring(kind), 3)
  end
  if type(shape) ~= "table" then
    err("body", 3, "a shape table", type(shape))
  end
  local fields = kind == "rect" and { "x", "y", "w", "h" } or { "x", "y", "r" }
  for _, f in ipairs(fields) do
    if type(shape[f]) ~= "number" then
      err("body", 3, "a shape table with numeric '" .. f .. "'", type(shape[f]))
    end
  end
  local size_field = kind == "rect" and "h" or "r"
  if shape[size_field] ~= nil and shape[size_field] <= 0 then
    error("physics.body: shape " .. size_field .. " must be > 0", 3)
  end
  if kind == "rect" and shape.w <= 0 then
    error("physics.body: shape w must be > 0", 3)
  end
  if opts ~= nil and type(opts) ~= "table" then
    err("body", 4, "a table or nil", type(opts))
  end
  local bounciness = 0
  local friction = 0
  local layer = "default"
  local mask = nil
  local static = false
  if opts then
    if opts.bounciness ~= nil then
      check_num("body", "opts.bounciness", opts.bounciness)
      if opts.bounciness < 0 then
        error("physics.body: opts.bounciness must be >= 0, got " .. tostring(opts.bounciness), 3)
      end
      bounciness = opts.bounciness
    end
    if opts.friction ~= nil then
      check_num("body", "opts.friction", opts.friction)
      if opts.friction < 0 then
        error("physics.body: opts.friction must be >= 0, got " .. tostring(opts.friction), 3)
      end
      friction = opts.friction
    end
    if opts.layer ~= nil then
      if type(opts.layer) ~= "string" then
        err("body", "opts.layer", "a string", type(opts.layer))
      end
      layer = opts.layer
    end
    if opts.mask ~= nil then
      if type(opts.mask) ~= "table" then
        err("body", "opts.mask", "an array of layer names or nil", type(opts.mask))
      end
      for i, name in ipairs(opts.mask) do
        if type(name) ~= "string" then
          err("body", "opts.mask[" .. i .. "]", "a layer name string", type(name))
        end
      end
      mask = opts.mask
    end
    static = opts.static == true
  end
  local body = {
    kind = kind,
    x = shape.x,
    y = shape.y,
    w = kind == "rect" and shape.w or nil,
    h = kind == "rect" and shape.h or nil,
    r = kind == "circle" and shape.r or nil,
    vx = 0,
    vy = 0,
    bounciness = bounciness,
    friction = friction,
    layer = layer,
    static = static,
    mask = mask,
    id = P.next_id,
  }
  P.next_id = P.next_id + 1
  world.bodies[#world.bodies + 1] = body
  if kind == "rect" then
    spatial.insert(world.broad, body, body.x, body.y, body.w, body.h)
  else
    spatial.insert_circle(world.broad, body, body.x, body.y, body.r)
  end
  return body
end

-- Narrow phase: the current-shape MTV for pushing `a` out of `o`, or nil
-- when separated. util.*_overlap is the gate; the axis math generalizes
-- the mouse_physics positional solver. nx, ny point from `o` toward `a`.
local function contact_rr(a, o)
  if not util.rect_overlap(a, o) then
    return nil
  end
  local ox = math.min(a.x + a.w, o.x + o.w) - math.max(a.x, o.x)
  local oy = math.min(a.y + a.h, o.y + o.h) - math.max(a.y, o.y)
  if ox < oy then
    if a.x + a.w / 2 < o.x + o.w / 2 then
      return -1, 0, ox
    end
    return 1, 0, ox
  end
  if a.y + a.h / 2 < o.y + o.h / 2 then
    return 0, -1, oy
  end
  return 0, 1, oy
end

local function contact_cc(a, o)
  if not util.circ_overlap(a, o) then
    return nil
  end
  local dx = a.x - o.x
  local dy = a.y - o.y
  local d = math.sqrt(dx * dx + dy * dy)
  if d > 0 then
    return dx / d, dy / d, a.r + o.r - d
  end
  return 0, -1, a.r + o.r -- coincident centers: push up (documented)
end

-- Circle `c` vs rect `r`: MTV for pushing the CIRCLE. Exact for face and
-- corner contacts (the closest point moves with the rect).
local function contact_cr(c, r)
  if not util.circ_rect_overlap(c, r) then
    return nil
  end
  local cx = util.clamp(c.x, r.x, r.x + r.w)
  local cy = util.clamp(c.y, r.y, r.y + r.h)
  local dx = c.x - cx
  local dy = c.y - cy
  local d = math.sqrt(dx * dx + dy * dy)
  if d > 0 then
    return dx / d, dy / d, c.r - d
  end
  -- Center inside the rect: exit through the nearest face.
  local left = c.x - r.x + c.r
  local right = r.x + r.w - c.x + c.r
  local top = c.y - r.y + c.r
  local bottom = r.y + r.h - c.y + c.r
  if left <= right and left <= top and left <= bottom then
    return -1, 0, left
  end
  if right <= top and right <= bottom then
    return 1, 0, right
  end
  if top <= bottom then
    return 0, -1, top
  end
  return 0, 1, bottom
end

local function contact(a, o)
  if a.kind == "rect" then
    if o.kind == "rect" then
      return contact_rr(a, o)
    end
    local nx, ny, pen = contact_cr(o, a)
    if not nx then
      return nil
    end
    return -nx, -ny, pen -- mirrored MTV: exact for the rect side too
  end
  if o.kind == "rect" then
    return contact_cr(a, o)
  end
  return contact_cc(a, o)
end

-- Velocity response on contact: reflect the normal component times
-- bounciness, scale the tangential component by (1 - friction). Only on
-- approach (vn < 0) — a separating contact never adds energy.
local function respond(b, nx, ny)
  local vn = b.vx * nx + b.vy * ny
  if vn < 0 then
    local e = b.bounciness
    local f = 1 - b.friction
    local rn = -e * vn
    b.vx = (b.vx - vn * nx) * f + rn * nx
    b.vy = (b.vy - vn * ny) * f + rn * ny
  end
end

local function allowed(self, other)
  local mask = self.mask
  if mask == nil then
    return true
  end
  for i = 1, #mask do
    if mask[i] == other.layer then
      return true
    end
  end
  return false
end

local function integrate(world)
  local dt = world.fixed
  local gx, gy = world.gravity.x, world.gravity.y
  local bodies = world.bodies
  for i = 1, #bodies do
    local b = bodies[i]
    if not b.static then
      b.vx = b.vx + gx * dt
      b.vy = b.vy + gy * dt
      b.x = b.x + b.vx * dt
      b.y = b.y + b.vy * dt
    end
  end
end

local function refresh_broad(world)
  local bodies = world.bodies
  for i = 1, #bodies do
    local b = bodies[i]
    if not b.static then
      spatial.move(world.broad, b, b.x, b.y)
    end
  end
end

-- Discover contacts per dynamic body (broad phase -> layer rule ->
-- narrow gate -> MTV), record the report, respond once per contact.
local function discover(world, contacts)
  local bodies = world.bodies
  local reports = world._reports
  for i = 1, #bodies do
    local b = bodies[i]
    if not b.static then
      local candidates
      if b.kind == "rect" then
        candidates = spatial.query_rect(world.broad, b)
      else
        candidates = spatial.query_circle(world.broad, b)
      end
      for k = 1, #candidates do
        local o = candidates[k]
        if o ~= b and allowed(b, o) then
          local nx, ny, pen = contact(b, o)
          if nx then
            contacts[#contacts + 1] = { a = b, o = o }
            local rep = reports[b]
            if not rep then
              rep = {}
              reports[b] = rep
            end
            rep[#rep + 1] = { other = o, nx = nx, ny = ny }
            respond(b, nx, ny)
          end
        end
      end
    end
  end
end

-- Positional passes on the discovered pairs, re-derived from the CURRENT
-- shapes each pass (a full push in an earlier pass empties the pair).
-- Max 8 iterations, then best-effort rest.
local function resolve(contacts)
  for _ = 1, 8 do
    local moved = false
    for k = 1, #contacts do
      local c = contacts[k]
      local nx, ny, pen = contact(c.a, c.o)
      if nx then
        moved = true
        if c.o.static then
          c.a.x = c.a.x + nx * pen
          c.a.y = c.a.y + ny * pen
        else
          local hx = nx * pen / 2
          local hy = ny * pen / 2
          c.a.x = c.a.x + hx
          c.a.y = c.a.y + hy
          c.o.x = c.o.x - hx
          c.o.y = c.o.y - hy
        end
      end
    end
    if not moved then
      break
    end
  end
end

local function step_slice(world)
  integrate(world)
  refresh_broad(world)
  world._reports = {} -- this slice's report; the old one is dropped here
  local contacts = {}
  discover(world, contacts)
  resolve(contacts)
end

---Advances one world. `dt` accumulates and simulates in world.fixed
---slices; omit dt to advance exactly one slice (manual pumping). With
---config.fixed_update set, the seam passes the fixed step and the
---accumulator is a pass-through. Runs even when world.paused (the seam
---skips paused worlds; a manual call is an explicit request).
---@param world table  from physics.new
---@param dt number|nil  game seconds (default world.fixed)
function physics.step(world, dt)
  check_world("step", 1, world)
  if dt == nil then
    dt = world.fixed
  else
    check_num("step", 2, dt)
    if dt < 0 then
      error("physics.step: dt must be >= 0, got " .. tostring(dt), 3)
    end
  end
  if world.fixed ~= world.fixed or world.fixed <= 0 then
    error("physics.step: world.fixed must be > 0, got " .. tostring(world.fixed), 3)
  end
  world.accumulator = world.accumulator + dt
  while world.accumulator >= world.fixed do
    world.accumulator = world.accumulator - world.fixed
    step_slice(world)
  end
end

---The contacts recorded for `body` THIS slice: a dense array of
---`{ other = body, nx = .., ny = .. }` (the push direction on `body`).
---Cleared at the start of the next slice. Copies out — treat as
---read-only. Errors when the body does not belong to the world.
---@param world table
---@param body table  a body of this world
---@return table contacts
function physics.collisions(world, body)
  check_world("collisions", 1, world)
  check_body("collisions", 2, body)
  local known = false
  for i = 1, #world.bodies do
    if world.bodies[i] == body then
      known = true
      break
    end
  end
  if not known then
    error("physics.collisions: arg 2 is not a body of this world (create it with physics.body)", 3)
  end
  local out = {}
  local reports = world._reports
  local src = reports and reports[body]
  if src then
    for i = 1, #src do
      out[i] = src[i]
    end
  end
  return out
end

---Tears a world down: removes every body from the world's spatial grid
---and the world from the auto-tick registry. Idempotent. The game drops
---its own reference (the world table itself is plain data you own).
---@param world table
function physics.destroy(world)
  check_world("destroy", 1, world)
  for i = 1, #world.bodies do
    spatial.remove(world.broad, world.bodies[i])
  end
  -- Plain-array registry: deterministic iteration beats weak-table
  -- elegance (worlds are few; explicit teardown is honest).
  for i = #P.worlds, 1, -1 do
    if P.worlds[i] == world then
      table.remove(P.worlds, i)
    end
  end
end

---Engine tick: step every live, unpaused world with the scaled dt.
---Called by the subsystem seam — do not call from game code.
function physics.tick(dt)
  for i = 1, #P.worlds do
    local w = P.worlds[i]
    if not w.paused then
      physics.step(w, dt)
    end
  end
end

-- Subsystem registration (see runtime/tick.lua). Wired after anim: the
-- seam order is timer -> tween -> anim -> physics.
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "physics", fn = physics.tick })
end

return physics
