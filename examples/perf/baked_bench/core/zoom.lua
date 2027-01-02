-- core/zoom.lua
-- Camera zoom state machine. Two mechanisms:
--   1. set(value)     — resting target, eased via exponential.
--   2. punch(amount)  — temporary kick added on top, linearly decays.
--
-- Read via Zoom.get(). Update once per frame via Zoom.update(dt).
-- Camera (core/camera.lua) caches this in Camera.zoom each frame.
--
-- Wiring: Zoom is state only. Rendering lives in Camera. Trigger zoom from
-- gameplay systems (boss death, parry, level-up) via Zoom.punch / Zoom.set
-- or the Juice.zoom / Juice.zoom_punch shortcuts.

local Zoom = {}

Zoom.current          = 1.0
Zoom.target           = 1.0
Zoom.speed            = 12.0     -- ease rate (higher = snappier convergence)
Zoom.punch_amount     = 0
Zoom.punch_timer      = 0
Zoom.punch_duration   = 0

local MIN_ZOOM = 0.5
local MAX_ZOOM = 10.0

local function clamp(v)
    if v < MIN_ZOOM then return MIN_ZOOM end
    if v > MAX_ZOOM then return MAX_ZOOM end
    return v
end

function Zoom.set(value, instant)
    Zoom.target = clamp(value or 1.0)
    if instant then Zoom.current = Zoom.target end
end

function Zoom.get_target()
    return Zoom.target
end

function Zoom.punch(amount, duration)
    Zoom.punch_amount   = amount or 0
    Zoom.punch_duration = duration or 0.3
    Zoom.punch_timer    = Zoom.punch_duration
end

function Zoom.update(dt)
    local rate = 1 - math.exp(-Zoom.speed * dt)
    Zoom.current = Zoom.current + (Zoom.target - Zoom.current) * rate

    if Zoom.punch_timer > 0 then
        Zoom.punch_timer = math.max(0, Zoom.punch_timer - dt)
    end
end

function Zoom.get()
    local punch = 0
    if Zoom.punch_timer > 0 and Zoom.punch_duration > 0 then
        local t = Zoom.punch_timer / Zoom.punch_duration
        punch = Zoom.punch_amount * t
    end
    return clamp(Zoom.current + punch)
end

function Zoom.reset()
    Zoom.current        = 1.0
    Zoom.target         = 1.0
    Zoom.punch_amount   = 0
    Zoom.punch_timer    = 0
    Zoom.punch_duration = 0
end

return Zoom