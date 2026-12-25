-- === camera (stub) ===

-- camera module (STUB) ------------------------------------------------------
-- Engine-side hybrid subsystem (runtime/camera.lua + a modelview apply in
-- the engine's draw path). The Love2D shim can emulate it with
-- love.graphics.translate/applyTransform, but v1 ships the documented stub
-- per policy: games using `camera.*` parse and load here; the view does not
-- move. Porting (wrap love.graphics.translate around the offset) is the
-- recorded follow-up.

camera = {}
camera.x = 0
camera.y = 0
function camera.set(pos_or_x, y)
  if type(pos_or_x) == "table" then pos_or_x, y = pos_or_x.x, pos_or_x.y end
  if type(pos_or_x) ~= "number" or type(y) ~= "number" then
    error("camera.set(x, y): both arguments must be numbers", 2)
  end
  camera.x, camera.y = math.floor(pos_or_x), math.floor(y)
end
function camera.push() end
function camera.pop() end
function camera.follow(target, opts) end
function camera.bounds(bx, by, bw, bh) end
function camera.screen_to_world(sx, sy)
  if type(sx) ~= "number" or type(sy) ~= "number" then
    error("camera.screen_to_world(sx, sy): both arguments must be numbers", 2)
  end
  return sx + camera.x, sy + camera.y
end
function camera.world_to_screen(wx, wy)
  if type(wx) ~= "number" or type(wy) ~= "number" then
    error("camera.world_to_screen(wx, wy): both arguments must be numbers", 2)
  end
  return wx - camera.x, wy - camera.y
end
function camera.tick(dt) end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "camera",
  install = function(S)
    S.camera = camera
    S.__domains.camera = camera
  end,
}
