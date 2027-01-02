-- core/camera.lua (v0.1)
-- Camera transform + culling. Player-anchored. Reads Zoom directly (Juice no
-- longer owns zoom state). Pan offset applied if CameraPan is enabled.
-- All camera-space culling lives here; the rest of the game calls these
-- helpers instead of computing its own cull rectangles.

local Juice     = require("core.juice")
local Zoom      = require("core.zoom")
local CameraPan = require("core.camera_pan")

local Camera = {}

Camera.x       = 0
Camera.y       = 0
Camera.zoom    = 1.0
Camera.shake_x = 0
Camera.shake_y = 0
Camera.pan_x   = 0
Camera.pan_y   = 0

local function screen_center()
    return usagi.GAME_W * 0.5, usagi.GAME_H * 0.5
end

function Camera.update(px, py, dt)
    dt = dt or (1 / 60)
    CameraPan.update(dt)
    Camera.pan_x = CameraPan.offset_x
    Camera.pan_y = CameraPan.offset_y

    local cx, cy = screen_center()
    Camera.x = (px or 0) - cx + Camera.pan_x
    Camera.y = (py or 0) - cy + Camera.pan_y
    Camera.zoom = Zoom.get()
    Camera.shake_x, Camera.shake_y = Juice.get_shake_offset()
end

function Camera.world_to_screen(wx, wy)
    local cx, cy = screen_center()
    local z = Camera.zoom
    local sx = wx - Camera.x
    local sy = wy - Camera.y
    return cx + (sx - cx) * z + Camera.shake_x,
           cy + (sy - cy) * z + Camera.shake_y
end

function Camera.screen_to_world(sx, sy)
    local cx, cy = screen_center()
    local z = Camera.zoom
    local dx = (sx - Camera.shake_x - cx) / z
    local dy = (sy - Camera.shake_y - cy) / z
    return dx + cx + Camera.x,
           dy + cy + Camera.y
end

function Camera.get_zoom() return Camera.zoom end

-- World-space cull rectangle of the current view, expanded by `margin`
-- (default 0), in world coords. Returns left, right, top, bottom.
-- zoom_aware (default true): the rect scales with Camera.zoom, so it matches
-- the pixels actually on screen. Pass false for a zoom-unscaled GAME_W x
-- GAME_H rect around the camera — a stable "in play" rect for gameplay
-- systems (separation, avoidance, body contact) that must not change with
-- transient zoom.
function Camera.cull_rect(margin, zoom_aware)
    margin = margin or 0
    local z = (zoom_aware ~= false) and Camera.zoom or 1
    if z <= 0 then z = 1 end
    local cx = Camera.x + usagi.GAME_W * 0.5
    local cy = Camera.y + usagi.GAME_H * 0.5
    local hw = (usagi.GAME_W * 0.5) / z
    local hh = (usagi.GAME_H * 0.5) / z
    return cx - hw - margin, cx + hw + margin, cy - hh - margin, cy + hh + margin
end

-- True if world point (wx, wy) lies inside the current cull rect.
function Camera.is_visible(wx, wy, margin)
    local l, r, t, b = Camera.cull_rect(margin)
    return wx >= l and wx <= r and wy >= t and wy <= b
end

-- True if screen point (sx, sy) lies on screen, expanded by `margin`
-- (default 0).
function Camera.is_on_screen(sx, sy, margin)
    local W, H = usagi.GAME_W, usagi.GAME_H
    margin = margin or 0
    return sx >= -margin and sx <= W + margin
       and sy >= -margin and sy <= H + margin
end

-- Screen-space bounds expanded by `margin` (default 0).
-- Returns left, right, top, bottom.
function Camera.screen_rect(margin)
    margin = margin or 0
    local W, H = usagi.GAME_W, usagi.GAME_H
    return -margin, W + margin, -margin, H + margin
end

function Camera.reset()
    Camera.x       = 0
    Camera.y       = 0
    Camera.zoom    = 1.0
    Camera.shake_x = 0
    Camera.shake_y = 0
    Camera.pan_x   = 0
    Camera.pan_y   = 0
    CameraPan.reset()
end

return Camera