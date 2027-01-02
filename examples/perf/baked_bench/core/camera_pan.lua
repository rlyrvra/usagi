-- core/camera_pan.lua
-- Camera pan stub — ported from scripts/UI/CameraPan.lua for future use.
-- Currently DISABLED by default. Enable via CameraPan.set_enabled(true).
-- Requires a "look" input action (not registered yet) to function.
-- When disabled (default), update() is a no-op and offsets stay at 0.
--
-- Usage when enabled:
--   Camera.update(px, py, dt) → pan offsets shift the view toward the cursor
--   while "look" is held. Eases back to centered when released.

local CameraPan = {}

CameraPan.offset_x    = 0
CameraPan.offset_y    = 0
CameraPan.strength    = 0.4     -- view shift per pixel cursor is from center
CameraPan.maxOffset   = 100     -- clamp on shift
CameraPan.followSpeed = 6       -- ease rate
CameraPan.enabled     = false   -- opt-in

local _input_ok, InputManager = pcall(require, "core.InputManager")

local function ease_toward(current, target, speed, dt)
    return current + (target - current) * math.min(1, speed * dt)
end

local function get_target()
    if not CameraPan.enabled then return 0, 0 end
    if not _input_ok or not InputManager or not InputManager.held then
        return 0, 0
    end
    if not InputManager.held("look") then return 0, 0 end

    local mx, my = input.mouse()
    local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
    local max = CameraPan.maxOffset

    local raw_x = (mx - cx) * CameraPan.strength
    local raw_y = (my - cy) * CameraPan.strength
    return math.max(-max, math.min(max, raw_x)),
           math.max(-max, math.min(max, raw_y))
end

function CameraPan.update(dt)
    if not CameraPan.enabled then
        CameraPan.offset_x = 0
        CameraPan.offset_y = 0
        return
    end
    local tx, ty = get_target()
    CameraPan.offset_x = ease_toward(CameraPan.offset_x, tx, CameraPan.followSpeed, dt)
    CameraPan.offset_y = ease_toward(CameraPan.offset_y, ty, CameraPan.followSpeed, dt)
end

function CameraPan.set_enabled(v)
    CameraPan.enabled = v and true or false
end

function CameraPan.is_active()
    if not CameraPan.enabled then return false end
    if not _input_ok or not InputManager or not InputManager.held then
        return false
    end
    return InputManager.held("look") or false
end

function CameraPan.reset()
    CameraPan.offset_x = 0
    CameraPan.offset_y = 0
end

return CameraPan