---@meta
-- meta/camera.lua (v1.1)
-- usagi.camera API stubs for lua-language-server.
-- Declarations only; never executed.

---World-to-screen view state (P2.1). A camera is an OFFSET in game pixels:
---world content drawn at (x, y) appears at (x - camera.x, y - camera.y). The
---engine applies the offset as one modelview translation, so every draw call
---moves together. The offset is always integer-valued; the view follows,
---clamps, and transforms through the functions below. Composes with
---`effect.screen_shake` (camera translates inside the RT, shake moves the
---blit afterwards).
---
---Frame contract (the anti-flicker guarantee): the frame's queued draws
---flush while the camera matrix is live, so a camera move is never one
---frame behind - sprites drawn under a moving camera cannot pop at the
---old offset (the 3.0 zoom round root-caused that order and locked it in
---with a headless probe).
camera = {}

---The current view offset, in game pixels. Mirrors maintained by the
---subsystem; read these, do not write them (use `camera.set`).
camera.x = 0

---The view scale mirror (1.0 = one world pixel per game pixel). Read it;
---change it through `camera.set_zoom`.
camera.zoom = 1.0

---Sets the view scale: 2.0 halves the visible world (zoomed in), 0.5
---doubles it. Clamped to 0.05..20. zoom != 1 trades the pixel grid for
---view coverage - the follow/bounds math and the world/screen transforms
---all speak the scaled view.
---@param z number  positive scale, clamped 0.05..20
function camera.set_zoom(z) end

---The current view offset, in game pixels. See `camera.x`.
camera.y = 0

---Sets the offset directly, in world pixels. `camera.set{x = n, y = n}`
---(table) form also works. Floors to integers, keeping the pixel grid.
---@param pos_or_x number|table  offset x, or `{ x = n, y = n }`
---@param y? number              offset y (when the two-number form is used)
function camera.set(pos_or_x, y) end

---Enters a nested view (portal or minimap inset): saves the current offset;
---`camera.set` inside the nested scope moves only the nested view. Balance
---with `camera.pop`.
function camera.push() end

---Exits the nested view, restoring the offset from before the matching
---`camera.push`. Popping with nothing on the stack is a catchable error.
function camera.pop() end

---Follows `target` (a table with numeric `x`/`y` fields the game updates).
---The follow tick runs on the engine frame loop, immediately before
---`_update`; with `fixed_update` set, the feel is frame-rate independent.
---opts: `deadzone = { w = n, h = n }` (how far the target may sit from the
---view center before the view moves; default `{ w = 0, h = 0 }` = tight),
---`lerp = 0..1` (fraction per 60Hz-frame the overshoot closes; default 0.2),
---`instant = true` snaps the view onto the target right now.
---`camera.follow(nil)` stops following; the view stays where it is.
---@param target table|nil  object with `x`/`y` fields, or nil to stop
---@param opts? table       `{ deadzone = {w,h}, lerp = n, instant = bool }`
function camera.follow(target, opts) end

---Constrains the view rect (game_width x game_height world pixels) to a
---world region. A world smaller than the view centers instead of jittering.
---`camera.bounds(nil)` clears the constraint.
---@param bx number|nil  world x, or nil to clear
---@param by number      world y
---@param bw number      world width (> 0)
---@param bh number      world height (> 0)
function camera.bounds(bx, by, bw, bh) end

---Converts a screen point (RT/game pixels, what `input.mouse_position`
---returns) into a world point. Returns two numbers.
---@param sx number  screen x
---@param sy number  screen y
---@return number wx, number wy
function camera.screen_to_world(sx, sy) end

---Converts a world point into a screen point. Inverse of
---`camera.screen_to_world`. Returns two numbers.
---@param wx number  world x
---@param wy number  world y
---@return number sx, number sy
function camera.world_to_screen(wx, wy) end

---The visible world rect at the current offset and zoom: `x, y, w, h` in
---world pixels. The culling pattern: read once per `_draw`, skip every
---draw whose box falls outside - the engine does not cull for you, so a
---scene with thousands of entities gates its own queue (the systems/camera
---example demos it with a toggle + a saved-draws counter).
---@return number x, number y, number w, number h
function camera.view() end

---Internal: the seam tick entry (follow math). Called by the engine's
---subsystem tick; do not call from game code.
---@param dt number  seconds since the last tick
function camera.tick(dt) end

---Internal: the engine half registers `native_set` / `native_push` /
---`native_pop` / `native_offset` / `native_set_zoom` / `native_zoom` on
---this table at setup; they are the bridge into the modelview apply and
---are not game-facing.
