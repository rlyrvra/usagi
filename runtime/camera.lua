-- camera: world-to-screen view state, the P2.1 flagship subsystem.
--
-- A camera is an OFFSET in game pixels: world content drawn at (x, y) appears
-- on screen at (x - camera.x, y - camera.y) (times camera.zoom). The engine
-- applies it as one modelview transform for the whole frame, so every draw
-- call (sprites, shapes, text, buffers, gpu particles) moves together with no
-- per-call math. The offset is always an integer: `camera.set` floors,
-- keeping the pixel grid intact.
--
-- There is NO automatic culling: off-view draws are still submitted. Games
-- with large worlds skip them with `camera.visible` / `camera.view_rect`.
--
-- Split of responsibilities (the reload story):
-- - the ENGINE holds the resolved offset and zoom (native_set/native_push/
--   native_pop/native_set_zoom + the modelview apply);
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
-- screen = (world - offset) * zoom, so the view covers GAME_W / zoom world
-- pixels. zoom != 1 trades the pixel grid for view coverage (tools, HD2D);
-- pixel-perfect games stay at 1.0.
-- `effect.screen_shake` composes cleanly: camera translates inside the RT,
-- shake offsets the blit afterwards. `gfx.clip_*` scissors in RT pixels and
-- is unaffected by the camera.
--
-- The engine-side closures (native_*) register onto this table right after
-- eval; they error helpfully if the engine half is missing (a shimmed build).

local camera = {}

-- Public mirrors of the engine state. The engine is the source of truth.
camera.x = 0
camera.y = 0
-- View scale (1.0 = one world pixel per game pixel). Change via set_zoom.
camera.zoom = 1.0

-- follow = { target = t, deadzone = {w, h}, lerp = 0..1, fresh = bool }
local follow = nil

-- World bounds from camera.bounds: { x, y, w, h } in world pixels, or nil.
local bounds = nil

-- The fractional view position. The engine offset is this, floored: flooring
-- the state itself would throw away sub-pixel follow progress.
local view = { x = 0.0, y = 0.0 }

-- Fractional views saved by push, so pop doesn't lose sub-pixel progress.
local saved = {}

local floor, huge = math.floor, math.huge

-- Flooring tolerance: a follow approaching from below ends at 99.999999...,
-- which a bare floor would leave one pixel short.
local EPS = 1e-6

local function is_finite(n)
  return type(n) == "number" and n == n and n ~= huge and n ~= -huge
end

-- The view size in world pixels at the current zoom.
local function view_size()
  local z = camera.zoom
  return (usagi.GAME_W or 320) / z, (usagi.GAME_H or 180) / z
end

-- Floors the fractional view into the engine and refreshes the mirrors.
local function push_engine()
  local x, y = floor(view.x + EPS), floor(view.y + EPS)
  camera.native_set(x, y)
  camera.x, camera.y = x, y
end

-- Clamps a view top-left inside the world bounds. A world smaller than the
-- view centers instead of jittering.
local function clamp_axis(v, start, size, span)
  if size < span then
    return start + (size - span) / 2
  end
  return math.max(start, math.min(v, start + size - span))
end

local function clamp_bounds(vx, vy)
  if not bounds then
    return vx, vy
  end
  local gw, gh = view_size()
  return clamp_axis(vx, bounds.x, bounds.w, gw), clamp_axis(vy, bounds.y, bounds.h, gh)
end

-- How far one axis must travel to bring the target back into the deadzone.
local function overshoot(d, half)
  if d > half then
    return d - half
  elseif d < -half then
    return d + half
  end
  return 0
end

-- Follow tick: moves the view toward the target outside the deadzone.
local function tick_follow(dt)
  if not follow then
    return
  end
  local t = follow.target
  local tx, ty = t.x, t.y
  if not (is_finite(tx) and is_finite(ty)) then
    error("camera.follow: target must have finite numeric x and y fields", 3)
  end
  local gw, gh = view_size()
  if follow.fresh then
    -- First tick: snap onto the target, don't lerp across the whole world.
    follow.fresh = false
    view.x, view.y = tx - gw / 2, ty - gh / 2
  else
    local dz = follow.deadzone
    local mx = overshoot(tx - (view.x + gw / 2), dz.w / 2)
    local my = overshoot(ty - (view.y + gh / 2), dz.h / 2)
    -- `lerp` is the per-60Hz-frame fraction, re-exponentiated for dt.
    local k = 1 - (1 - follow.lerp) ^ (dt * 60)
    view.x = view.x + mx * k
    view.y = view.y + my * k
  end
  view.x, view.y = clamp_bounds(view.x, view.y)
  push_engine()
end

---------------------------------------------------------------------------
-- Public surface
---------------------------------------------------------------------------

--- Sets the camera offset directly, in world pixels. `camera.set{x=, y=}`
--- table form also works. Floors to integers. Not clamped to bounds, and an
--- active follow overrides it on the next tick.
function camera.set(pos_or_x, y)
  if type(pos_or_x) == "table" then
    pos_or_x, y = pos_or_x.x, pos_or_x.y
  end
  if not (is_finite(pos_or_x) and is_finite(y)) then
    error("camera.set(x, y): both arguments must be finite numbers", 2)
  end
  view.x, view.y = pos_or_x, y
  push_engine()
end

--- Enter a nested view (portal/minimap insets): saves the current offset;
--- `camera.set` inside the nested scope moves only the nested view.
function camera.push()
  camera.native_push()
  saved[#saved + 1] = { x = view.x, y = view.y }
end

--- Exit the nested view. Underflow (pop without push) is a catchable error.
function camera.pop()
  camera.native_pop() -- raises on underflow, before we touch our stack
  local prev = table.remove(saved)
  camera.x, camera.y = camera.native_offset()
  camera.zoom = camera.native_zoom()
  if prev then
    view.x, view.y = prev.x, prev.y
  else
    view.x, view.y = camera.x, camera.y
  end
end

--- Starts following `target` (a table with numeric x/y fields the game
--- updates). opts: { deadzone = {w, h} (default 0,0 = tight), lerp = 0..1
--- (default 0.2), instant = true snaps the view to the target now }.
--- camera.follow(nil) stops following; the view stays where it is.
function camera.follow(target, opts)
  if target == nil then
    follow = nil
    return
  end
  if type(target) ~= "table" then
    error("camera.follow(target, opts?): target must be a table with x/y or nil", 2)
  end
  if not (is_finite(target.x) and is_finite(target.y)) then
    error("camera.follow: target must have finite numeric x and y fields", 2)
  end
  opts = opts or {}
  local dz = opts.deadzone or { w = 0, h = 0 }
  if type(dz) ~= "table" or not (is_finite(dz.w) and is_finite(dz.h)) or dz.w < 0 or dz.h < 0 then
    error("camera.follow: opts.deadzone must be { w = number >= 0, h = number >= 0 }", 2)
  end
  local lerp = opts.lerp or 0.2
  if not is_finite(lerp) or lerp < 0 or lerp > 1 then
    error("camera.follow: opts.lerp must be a number in 0..1", 2)
  end
  follow = { target = target, deadzone = dz, lerp = lerp, fresh = true }
  if opts.instant then
    tick_follow(0)
  end
end

--- Constrains the FOLLOW view to a world region: camera.bounds(x, y, w, h),
--- or camera.bounds(nil) to clear. Applied on the follow tick (and on zoom
--- while following). A world smaller than the view centers.
function camera.bounds(bx, by, bw, bh)
  if bx == nil then
    bounds = nil
    return
  end
  if not (is_finite(bx) and is_finite(by) and is_finite(bw) and is_finite(bh)) then
    error("camera.bounds(x, y, w, h): all four arguments must be finite numbers", 2)
  end
  if bw <= 0 or bh <= 0 then
    error("camera.bounds: w and h must be > 0", 2)
  end
  bounds = { x = bx, y = by, w = bw, h = bh }
end

--- Sets the view scale: 2.0 halves the coverage (zoomed in), 0.5 doubles it.
--- Clamped to 0.05..20 by the engine. While following (outside push/pop) the
--- view center is preserved; otherwise the top-left stays put.
function camera.set_zoom(z)
  if type(z) ~= "number" or z ~= z or z <= 0 then
    error("camera.set_zoom(z): z must be a number > 0", 2)
  end
  local old_w, old_h = view_size()
  camera.native_set_zoom(z)
  camera.zoom = camera.native_zoom()
  if follow and not follow.fresh and #saved == 0 then
    local w, h = view_size()
    view.x, view.y = clamp_bounds(view.x + (old_w - w) / 2, view.y + (old_h - h) / 2)
    push_engine()
  end
end

--- The visible world rect at the current offset and zoom: x, y, w, h.
--- Handy for culling tilemaps by row/column range.
function camera.view_rect()
  local w, h = view_size()
  return camera.x, camera.y, w, h
end

--- True if the world rect (x, y, w, h) touches the view. w/h default to 0 (a
--- point). `margin` (default 0) grows the view, for rotated or scaled art
--- that extends past its rect.
function camera.visible(x, y, w, h, margin)
  w, h, margin = w or 0, h or 0, margin or 0
  local vx, vy = camera.x, camera.y
  local vw, vh = view_size()
  return x + w >= vx - margin
    and x <= vx + vw + margin
    and y + h >= vy - margin
    and y <= vy + vh + margin
end

--- Where to DRAW the followed object (and anything attached to it) so it
--- doesn't flicker: returns a world position at a whole screen-pixel distance
--- from the camera. The smoothed view trails by a fraction of a pixel, and
--- rounding the two apart makes the object jitter. Draw only; keep the
--- object's real position for game logic.
function camera.snap(x, y)
  if type(x) ~= "number" or type(y) ~= "number" then
    error("camera.snap(x, y): both arguments must be numbers", 2)
  end
  local z = camera.zoom
  return camera.x + floor((x - view.x) * z + 0.5 + EPS) / z,
    camera.y + floor((y - view.y) * z + 0.5 + EPS) / z
end

--- Screen (RT/game-pixel) point -> world point; two returns.
function camera.screen_to_world(sx, sy)
  if type(sx) ~= "number" or type(sy) ~= "number" then
    error("camera.screen_to_world(sx, sy): both arguments must be numbers", 2)
  end
  return sx / camera.zoom + camera.x, sy / camera.zoom + camera.y
end

--- World point -> screen point; two returns.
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