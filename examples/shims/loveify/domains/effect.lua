-- === effect ===

-- effect module -----------------------------------------------------------
-- Engine-level juice primitives. Stacking rule across all four:
-- longer duration wins; for the magnitude param the latest call wins.
-- That way `effect.screen_shake(0.1, 2)` followed by
-- `effect.screen_shake(0.5, 4)` gives 0.5s at intensity 4 (the union
-- of both calls), and spam-calling is safe.
--
-- Timers decay with real wall-clock dt (not affected by slow_mo).
-- Hitstop freezes `_update` for its duration; `_draw` and effect decay
-- continue. Shake offset is applied to the canvas blit position so the
-- whole rendered frame rattles. Flash is a full-screen color overlay
-- drawn after `_draw` so the player can still see the game underneath
-- the fading tint.

effect = {}

efx = {
  hitstop_left = 0,
  shake_left = 0, shake_total = 0, shake_intensity = 0,
  flash_left = 0, flash_total = 0, flash_color = 0,
  slow_mo_left = 0, slow_mo_scale = 1,
}

function effect.hitstop(time)
  local t = math.max(0, time or 0)
  if t > efx.hitstop_left then efx.hitstop_left = t end
end

function effect.screen_shake(time, intensity)
  local t = math.max(0, time or 0)
  if t > efx.shake_left then
    efx.shake_left = t
    efx.shake_total = t
  end
  efx.shake_intensity = math.max(0, intensity or 0)
end

function effect.flash(time, color)
  local t = math.max(0, time or 0)
  if t > efx.flash_left then
    efx.flash_left = t
    efx.flash_total = t
  end
  efx.flash_color = color or 0
end

function effect.slow_mo(time, scale)
  local t = math.max(0, time or 0)
  if t > efx.slow_mo_left then efx.slow_mo_left = t end
  efx.slow_mo_scale = math.max(0, scale or 0)
end

function effect.stop()
  efx.hitstop_left = 0
  efx.shake_left = 0; efx.shake_total = 0; efx.shake_intensity = 0
  efx.flash_left = 0; efx.flash_total = 0; efx.flash_color = 0
  efx.slow_mo_left = 0; efx.slow_mo_scale = 1
  efx.tr = nil
end

-- Scene transition. The engine draws fades, wipes, and irises on the RT;
-- the shim implements the full timing contract but renders every kind as
-- a fade (documented limitation - wipes/iris need the engine's overlay
-- shapes). Covered/cancel semantics are identical to the engine.
function effect.transition(seconds, kind, color, opts)
  local hold = 0
  if type(opts) == "table" and type(opts.hold) == "number" then
    hold = math.max(0, opts.hold)
  end
  efx.tr = { t = 0, phase = math.max(0.001, seconds or 0.5), hold = hold }
end

function effect.transition_covered()
  local tr = efx.tr
  if not tr then return false end
  return tr.t >= tr.phase and tr.t < tr.phase + tr.hold + 1e-6
end

function effect.transition_cancel()
  efx.tr = nil
end

-- Internal helpers used by love.update / love.draw.

function effect_tick(dt)
  efx.hitstop_left = math.max(0, efx.hitstop_left - dt)
  efx.shake_left = math.max(0, efx.shake_left - dt)
  efx.flash_left = math.max(0, efx.flash_left - dt)
  efx.slow_mo_left = math.max(0, efx.slow_mo_left - dt)
  if efx.slow_mo_left == 0 then efx.slow_mo_scale = 1 end
  if efx.tr then
    efx.tr.t = efx.tr.t + dt
    if efx.tr.t >= efx.tr.phase * 2 + efx.tr.hold then efx.tr = nil end
  end
end

-- Returns the transition's fade alpha for this frame (0..1), or nil when
-- no transition is in flight. Called by love.draw's overlay section.
function transition_alpha()
  local tr = efx.tr
  if not tr then return nil end
  local p
  if tr.t < tr.phase then
    p = tr.t / tr.phase
  elseif tr.t < tr.phase + tr.hold then
    p = 1
  else
    p = 1 - math.min(1, (tr.t - tr.phase - tr.hold) / tr.phase)
  end
  return math.max(0, math.min(1, p))
end

function effect_shake_offset()
  if efx.shake_left <= 0 or efx.shake_total <= 0 then return 0, 0 end
  local decay = efx.shake_left / efx.shake_total
  local mag = efx.shake_intensity * decay
  local angle = math.random() * math.pi * 2
  return math.cos(angle) * mag, math.sin(angle) * mag
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "effect",
  install = function(S)
    S.effect = effect
    S.__domains.effect = effect
  end,
}
