-- camera: world-to-screen view state, the P2.1 flagship subsystem.
--
-- A camera is an OFFSET in game pixels: world content drawn at (x, y) appears
-- on screen at (x - camera.x, y - camera.y). The engine applies the offset as
-- one modelview translation for the whole frame, so every draw call (sprites,
-- shapes, text, buffers, gpu particles) moves together with no per-call math.
-- The offset is always an integer: `camera.set` floors, keeping the pixel
-- grid intact.
--
-- Split of responsibilities (the reload story):
-- - the ENGINE holds only the resolved offset (native_set/native_push/
--   native_pop + the modelview apply);
-- - THIS module owns follow/bounds/deadzone state in plain Lua tables, so a
--   live reload edits the follow feel like any other Lua state (the tick seam
--   re-reads the module table; engine state is untouched by reloads).
-- - F5 (hard reset) rebuilds the VM and calls camera_reset: offset and stack
--   return to the identity view. Live reload keeps both.
--
-- Follow runs on the subsystem tick seam (see runtime/tick.lua), immediately
-- before _update: with `fixed_update` set the seam steps per fixed step, so
-- the follow feel is frame-rate independent for free.
--
-- Platform notes: v3.0 adds ZOOM (camera.set_zoom / the camera.zoom mirror):
-- the modelview scales the world, screen = (world - offset) * zoom, so the
-- view covers GAME_W / zoom world pixels. zoom != 1 trades the pixel grid
-- for view coverage (tools, HD2D); pixel-perfect games stay at 1.0.
-- `effect.screen_shake` composes cleanly: camera translates inside the RT,
-- shake offsets the blit afterwards. `gfx.clip_*` scissors in RT pixels and
-- is unaffected by the camera.
--
-- The engine-side closures (native_*) register onto this table right after
-- eval; they error helpfully if the engine half is missing (a shimmed build).

local camera = {}

-- Public mirrors of the engine offset, synced on every state change. Games
-- read `camera.x` / `camera.y`; the engine stays the single source of truth
-- and these are mirrors.
camera.x = 0
camera.y = 0
-- The view scale mirror (1.0 = one world pixel per game pixel). Read it;
-- change it through camera.set_zoom.
camera.zoom = 1.0

-- The effective view size in world pixels at the current zoom (the follow
-- and bounds math all speak this).
local function view_size()
  local z = camera.zoom
  return (usagi.GAME_W or 320) / z, (usagi.GAME_H or 180) / z
end

-- Follow state. Plain table: dumpable, reload-editable, no closures.
-- follow = { target = t, deadzone = {w, h}, lerp = 0..1, fresh = bool }
local follow = nil

-- World bounds from camera.bounds: { x, y, w, h } in world pixels, or nil.
local bounds = nil

-- The fractional view position, in world pixels. The engine offset is the
-- floored view: flooring every tick would throw away the sub-pixel progress
-- and the follow would undershoot under fixed_update (six 1/360 steps must
-- land where one 1/60 step lands). Mirrors the fixed-timestep design: float
-- state, integer draw contract.
local view = { x = 0.0, y = 0.0 }

local floor = math.floor

-- Refreshes the mirrors (and the fractional view) from the engine truth. The
-- single place the Lua state updates after a native operation we did not
-- originate (pop, reset).
local function cam_sync()
  camera.x, camera.y = camera.native_offset()
  view.x, view.y = camera.x, camera.y
  camera.zoom = camera.native_zoom()
end

-- Pushes the fractional view into the engine (floored) and refreshes the
-- mirrors. The single choke point for every offset change we originate.
local function push_engine()
  local x, y = floor(view.x), floor(view.y)
  camera.native_set(x, y)
  camera.x, camera.y = x, y
end

-- Clamps a view rect (view.x, view.y, GAME_W, GAME_H) inside the world
-- bounds. A world smaller than the view centers instead of jittering.
local function clamp_bounds(vx, vy)
  if not bounds then
    return vx, vy
  end
  local gw, gh = view_size()
  if bounds.w < gw then
    vx = bounds.x + (bounds.w - gw) / 2
  else
    vx = math.max(bounds.x, math.min(vx, bounds.x + bounds.w - gw))
  end
  if bounds.h < gh then
    vy = bounds.y + (bounds.h - gh) / 2
  else
    vy = math.max(bounds.y, math.min(vy, bounds.y + bounds.h - gh))
  end
  return vx, vy
end

-- Follow tick: moves the view toward the target inside the deadzone. Runs on
-- the seam, so `dt` is the fixed step when fixed_update is set.
local function tick_follow(dt)
  if not follow or not follow.target then
    return
  end
  local t = follow.target
  local tx, ty = t.x, t.y
  if type(tx) ~= "number" or type(ty) ~= "number" then
    error("camera.follow: target must have numeric x and y fields", 3)
  end
  local gw, gh = view_size()
  if follow.fresh then
    -- First tick of a follow: snap the view center onto the target, don't
    -- lerp across the whole world.
    follow.fresh = false
    view.x, view.y = tx - gw / 2, ty - gh / 2
  else
    local dz = follow.deadzone
    -- View center = view top-left (view.x, view.y) + view size / 2.
    -- Overshoot outside the deadzone box is what moves the view.
    local dx = tx - (view.x + gw / 2)
    local dy = ty - (view.y + gh / 2)
    local mx, my = 0, 0
    if dx > dz.w / 2 then
      mx = dx - dz.w / 2
    elseif dx < -dz.w / 2 then
      mx = dx + dz.w / 2
    end
    if dy > dz.h / 2 then
      my = dy - dz.h / 2
    elseif dy < -dz.h / 2 then
      my = dy + dz.h / 2
    end
    -- Frame-rate-independent lerp: `lerp` is the per-60Hz-frame fraction,
    -- re-exponentiated for the actual dt (equal under fixed_update). The
    -- math runs on the fractional view, so sub-pixel progress carries.
    local k = 1 - (1 - follow.lerp) ^ (dt * 60)
    view.x, view.y = view.x + mx * k, view.y + my * k
  end
  view.x, view.y = clamp_bounds(view.x, view.y)
  push_engine()
end

---------------------------------------------------------------------------
-- Public surface
---------------------------------------------------------------------------

--- Sets the camera offset directly, in world pixels. `camera.set{x=, y=}`
--- table form also works. Floors to integers.
function camera.set(pos_or_x, y)
  if type(pos_or_x) == "table" then
    pos_or_x, y = pos_or_x.x, pos_or_x.y
  end
  if type(pos_or_x) ~= "number" or type(y) ~= "number" then
    error("camera.set(x, y): both arguments must be numbers", 2)
  end
  view.x, view.y = pos_or_x, y
  push_engine()
end

--- Enter a nested view (portal/minimap insets): saves the current offset;
--- `camera.set` inside the nested scope moves only the nested view.
function camera.push()
  camera.native_push()
end

--- Exit the nested view. Underflow (pop without push) is a catchable error.
function camera.pop()
  camera.native_pop()
  cam_sync()
end

--- Starts following `target` (a table with numeric x/y fields the game
--- updates). opts: { deadzone = {w, h} (default 0,0 = tight), lerp = 0..1
--- (default 0.2), instant = true snaps the view to the target now }.
--- camera.follow(nil) stops following; the view stays where it is.
function camera.follow(target, opts)
  if target ~= nil and type(target) ~= "table" then
    error("camera.follow(target, opts?): target must be a table with x/y or nil", 2)
  end
  if target == nil then
    follow = nil
    return
  end
  opts = opts or {}
  local dz = opts.deadzone or { w = 0, h = 0 }
  if type(dz) ~= "table" or type(dz.w) ~= "number" or type(dz.h) ~= "number" then
    error("camera.follow: opts.deadzone must be { w = number, h = number }", 2)
  end
  local lerp = opts.lerp or 0.2
  if type(lerp) ~= "number" or lerp < 0 or lerp > 1 then
    error("camera.follow: opts.lerp must be a number in 0..1", 2)
  end
  follow = { target = target, deadzone = dz, lerp = lerp, fresh = true }
  if opts.instant then
    tick_follow(0)
  end
end

--- Constrains the view rect to a world region: camera.bounds(x, y, w, h), or
--- camera.bounds(nil) to clear. A world smaller than the view centers.
function camera.bounds(bx, by, bw, bh)
  if bx == nil then
    bounds = nil
    return
  end
  if
    type(bx) ~= "number"
    or type(by) ~= "number"
    or type(bw) ~= "number"
    or type(bh) ~= "number"
  then
    error("camera.bounds(x, y, w, h): all four arguments must be numbers", 2)
  end
  if bw <= 0 or bh <= 0 then
    error("camera.bounds: w and h must be > 0", 2)
  end
  bounds = { x = bx, y = by, w = bw, h = bh }
end

--- Sets the view scale: 1.0 = one world pixel per game pixel, 2.0 halves
--- the coverage (zoomed in), 0.5 doubles it. Clamped to 0.05..20. zoom != 1
--- trades the pixel grid for coverage - the engine scales the modelview.
function camera.set_zoom(z)
  if type(z) ~= "number" or z ~= z or z <= 0 then
    error("camera.set_zoom(z): z must be a number > 0", 2)
  end
  camera.native_set_zoom(z)
  camera.zoom = camera.native_zoom()
end

--- Screen (RT/game-pixel) point -> world point; two returns. Inverse of the
--- modelview: screen = (world - offset) * zoom.
function camera.screen_to_world(sx, sy)
  if type(sx) ~= "number" or type(sy) ~= "number" then
    error("camera.screen_to_world(sx, sy): both arguments must be numbers", 2)
  end
  return sx / camera.zoom + camera.x, sy / camera.zoom + camera.y
end

--- World point -> screen point (inverse of screen_to_world); two returns.
function camera.world_to_screen(wx, wy)
  if type(wx) ~= "number" or type(wy) ~= "number" then
    error("camera.world_to_screen(wx, wy): both arguments must be numbers", 2)
  end
  return (wx - camera.x) * camera.zoom, (wy - camera.y) * camera.zoom
end

--- The visible world rect: (x, y, w, h) in world pixels at the current
--- offset and zoom. The culling pattern reads this once per frame and
--- skips every draw whose box falls outside it - the engine still culls
--- nothing for you (a draw outside the view is a cheap clipped batch
--- entry, not free), so a scene with thousands of entities should gate
--- its own queue. The camera example demos the pattern (key 5 / BTN4).
function camera.view()
  local gw, gh = view_size()
  return camera.x, camera.y, gw, gh
end

--- Internal: the seam tick entry (follow math). Registered below.
function camera.tick(dt)
  if type(dt) ~= "number" then
    return
  end
  tick_follow(dt)
end

-- Subsystem registration (see runtime/tick.lua). Runtime files evaluate once
-- per VM, so this appends exactly once; F5 rebuilds the VM and the seam with
-- it. Order: camera registers after anim (engine half wires it right after
-- the runtime eval in setup_api).
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "camera", fn = camera.tick })
end

return camera
