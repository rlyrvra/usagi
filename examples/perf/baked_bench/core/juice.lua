-- core/Juice.lua (v0.3)
-- Pulse effects: shake, hitstop, flash, slow-mo. Zoom state lives in
-- core/zoom.lua; Juice only forwards zoom triggers.
--
-- Slow-mo: effective_scale = 1.0 - (1.0 - requested) * mult
--   → 0.3 requested × 0.5 mult = 0.65 (half-strength)
--   → 0.3 requested × 0.0 mult = 1.0 (no effect)
-- Zoom:
--   zoom_punch(amount)   → Zoom.punch(amount * mult)         [transient kick]
--   zoom_set(target)     → Zoom.set(1.0 + (target-1) * mult) [resting state]
--   → 0 mult means "always 1.0×", disabling both punches and resting zooms.
--
-- Multipliers are refreshed only when GameSettingSystem calls
-- Juice.set_settings(State.settings). Per-frame overhead is zero.

local Zoom = require("core.zoom")

local Juice = {}

-- ─── Pulse state ──────────────────────────────────────────────────────
local shake_timer, shake_intensity = 0, 0
local hitstop_timer = 0
local slow_mo_timer, slow_mo_scale = 0, 1.0
local flash_timer, flash_intensity = 0, 0.0
local flash_base_intensity         = 0.0    -- v0.3: peak intensity for linear fade
local flash_duration               = 0.0    -- v0.3: original duration for linear fade
local flash_color, flash_mode = gfx.COLOR_WHITE, "border"

local pending = {}

-- Multipliers (0..1)
local flash_multiplier     = 1.0
local shake_multiplier     = 1.0
local hitstop_multiplier   = 1.0
local slow_mo_multiplier   = 1.0
local zoom_multiplier      = 1.0

function Juice.set_settings(t)
    flash_multiplier   = (t and t.flash_intensity)        or 1.0
    shake_multiplier   = (t and t.camera_shake_intensity) or 1.0
    hitstop_multiplier = (t and t.hitstop_intensity)      or 1.0
    slow_mo_multiplier = (t and t.slow_mo_intensity)      or 1.0
    zoom_multiplier    = (t and t.zoom_intensity)         or 1.0
end

function Juice.reset()
    shake_timer, shake_intensity = 0, 0
    hitstop_timer = 0
    slow_mo_timer, slow_mo_scale = 0, 1.0
    flash_timer, flash_intensity = 0, 0.0
    flash_base_intensity         = 0.0
    flash_duration               = 0.0
    flash_color, flash_mode = gfx.COLOR_WHITE, "border"
    pending = {}
    Zoom.reset()
end

-- ─── Zoom triggers (delegate to Zoom, scaled by setting) ─────────────
function Juice.zoom_set(target, instant)
    if target == nil then
        Zoom.set(nil, instant)
        return
    end
    local scaled = 1.0 + (target - 1.0) * zoom_multiplier
    Zoom.set(scaled, instant)
end

function Juice.zoom_punch(amount, duration)
    if zoom_multiplier <= 0 then return end
    Zoom.punch(amount * zoom_multiplier, duration)
end

function Juice.reset_zoom()  Zoom.reset() end
function Juice.get_zoom()    return Zoom.get() end
function Juice.get_combined_zoom() return Zoom.get() end

-- ─── Pulse triggers ──────────────────────────────────────────────────
function Juice.screen_shake(time, intensity)
    if time > 0 and intensity > 0 then
        pending[#pending + 1] = { kind = "shake", time = time, intensity = intensity }
    end
end

function Juice.hitstop(time)
    if time > 0 then
        pending[#pending + 1] = { kind = "hitstop", time = time }
    end
end

function Juice.flash(duration, color, mode, intensity)
    if duration <= 0 then return end
    pending[#pending + 1] = {
        kind = "flash", duration = duration,
        color = color or gfx.COLOR_WHITE,
        mode = mode or "border",
        intensity = intensity or 1.0,
    }
end

function Juice.slow_mo(time, scale)
    if time > 0 then
        pending[#pending + 1] = { kind = "slow_mo",
            time = time, scale = math.min(1.0, scale) }
    end
end

-- ─── Tick ────────────────────────────────────────────────────────────
local function consume_pending()
    local s_time, s_int   = 0, 0
    local hs_time         = 0
    local fl_dur, fl_col  = 0, nil
    local fl_mode, fl_int = nil, 0
    local sm_time, sm_sc  = 0, 1.0

    for _, p in ipairs(pending) do
        if p.kind == "shake" then
            s_time = math.max(s_time, p.time)
            s_int  = math.max(s_int,  p.intensity)
        elseif p.kind == "hitstop" then
            hs_time = math.max(hs_time, p.time)
        elseif p.kind == "flash" then
            local eff = p.intensity * flash_multiplier
            if eff > fl_int then
                fl_dur, fl_col, fl_mode, fl_int = p.duration, p.color, p.mode, eff
            end
        elseif p.kind == "slow_mo" then
            local eff_scale = 1.0 - (1.0 - p.scale) * slow_mo_multiplier
            if p.time > sm_time then
                sm_time, sm_sc = p.time, eff_scale
            end
        end
    end

    if s_time > 0 then
        local e = s_int * shake_multiplier
        if e > 0 then
            shake_timer     = math.max(shake_timer, s_time)
            shake_intensity = math.max(shake_intensity, e)
            effect.screen_shake(s_time, e)
        end
    end
    if hs_time > 0 then
        local e = hs_time * hitstop_multiplier
        if e > 0 then
            hitstop_timer = math.max(hitstop_timer, e)
            effect.hitstop(e)
        end
    end
    if fl_int > 0 and fl_dur > 0 then
        flash_timer           = math.max(flash_timer, fl_dur)
        flash_color           = fl_col
        flash_mode            = fl_mode
        flash_intensity       = fl_int
        flash_base_intensity  = fl_int   -- v0.3
        flash_duration        = fl_dur   -- v0.3
        if fl_mode == "full" then effect.flash(fl_dur, fl_col) end
    end
    if sm_time > 0 and sm_sc < 1.0 then
        slow_mo_timer = math.max(slow_mo_timer, sm_time)
        slow_mo_scale = math.min(slow_mo_scale, sm_sc)
        effect.slow_mo(sm_time, sm_sc)
    end

    pending = {}
end

local function decay_pulses(dt)
    if shake_timer > 0 then
        shake_timer = shake_timer - dt
        if shake_timer <= 0 then shake_timer, shake_intensity = 0, 0 end
    end
    if hitstop_timer > 0 then hitstop_timer = math.max(0, hitstop_timer - dt) end
    if slow_mo_timer > 0 then
        slow_mo_timer = slow_mo_timer - dt
        if slow_mo_timer <= 0 then slow_mo_timer, slow_mo_scale = 0, 1.0 end
    end
    if flash_timer > 0 then
        flash_timer = flash_timer - dt
        if flash_timer > 0 and flash_duration > 0 then
            -- v0.3: linear fade from base intensity. No compounding, so
            -- short flashes (0.03–0.08s) remain visible on their first
            -- draw. Full-duration flashes still end at 0.
            flash_intensity = flash_base_intensity * (flash_timer / flash_duration)
        else
            flash_intensity = 0
        end
    end
end

function Juice.tick(dt)
    consume_pending()
    decay_pulses(dt)
    Zoom.update(dt)
end

-- ─── Queries ─────────────────────────────────────────────────────────
function Juice.get_shake_offset()
    if shake_timer <= 0 or shake_intensity <= 0 then return 0, 0 end
    return (math.random() - 0.5) * 2 * shake_intensity,
           (math.random() - 0.5) * 2 * shake_intensity
end

function Juice.get_time_scale()
    return slow_mo_timer > 0 and slow_mo_scale or 1.0
end

function Juice.get_camera_zoom_factor() return Zoom.get() end
function Juice.is_camera_zoom_active()  return Zoom.get() ~= 1.0 end

function Juice.draw_flash()
    if flash_mode ~= "border" or flash_intensity <= 0 then return end
    local thickness = math.ceil(flash_intensity * 12)
    local gw, gh = usagi.GAME_W, usagi.GAME_H
    local alpha = math.min(0.7, flash_intensity * 0.8)
    gfx.rect_fill(0,               0,              gw,        thickness, flash_color, alpha)
    gfx.rect_fill(0,               gh - thickness, gw,        thickness, flash_color, alpha)
    gfx.rect_fill(0,               0,              thickness, gh,        flash_color, alpha)
    gfx.rect_fill(gw - thickness,  0,              thickness, gh,        flash_color, alpha)
end

return Juice