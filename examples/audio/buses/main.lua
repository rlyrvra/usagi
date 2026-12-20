-- name = audio buses demo

-- Bus levels (P2.2): `final = call x master x bus`. The sfx bus and the
-- music bus move independently; ducks ramp linearly and hold; mutes
-- remember their prior level. The music here is the demo's own loop, so
-- the ramps are audible without any assets beyond the default project.
--   BTN1 / 1 -> duck the music bus to 0.2 over 1.5s (then hold)
--   BTN2 / 2 -> duck it back to 1.0 over 1.5s
--   BTN3 / 3 -> mute/unmute the sfx bus (remembers its level)
--   LEFT/RIGHT -> nudge the sfx bus by 0.1; the readout shows both levels
--   Z (BTN5) -> USAGI_AUDIO_SMOKE=1 probe: duck, tick frames, verify the
--               ramped read-back reaches the target exactly
--
-- Smoke: USAGI_AUDIO_SMOKE=1 runs frames, probes bus levels + the ramp,
-- exits nonzero on failure.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.smoke = (os.getenv("USAGI_AUDIO_SMOKE") ~= nil)
    State.smoke_frame = 0
    -- The demo loop (any looping track ships in the default project; the
    -- pcall keeps the demo honest on projects without one).
    pcall(function() music.loop("loop") end)
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 5 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    audio.duck("music", 0.2, 1.5)
    log("duck music -> 0.2 over 1.5s")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    audio.duck("music", 1.0, 1.5)
    log("duck music -> 1.0 over 1.5s")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    if audio.bus("sfx") == 0 then
      audio.unmute("sfx")
      log("sfx unmuted (restored)")
    else
      audio.mute("sfx")
      log("sfx muted (level remembered)")
    end
  end
  if input.pressed(input.LEFT) then
    audio.bus_volume("sfx", audio.bus("sfx") - 0.1)
  end
  if input.pressed(input.RIGHT) then
    audio.bus_volume("sfx", audio.bus("sfx") + 0.1)
  end
  if input.key_pressed(input.KEY_Z) or input.pressed(input.BTN5) then
    sfx.play("blip")
  end

  -- Smoke self-run: duck, verify the ramp moves and lands exactly.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 5 then
      audio.duck("music", 0.25, 1.0)
      local v = audio.bus("music")
      if math.abs(v - 1.0) > 1e-5 then
        error("USAGI_AUDIO_SMOKE: duck did not start at the current level, got " .. v)
      end
    elseif State.smoke_frame == 65 then
      local v = audio.bus("music")
      if math.abs(v - 0.25) > 1e-5 then
        error("USAGI_AUDIO_SMOKE: ramp did not land on target, got " .. v)
      end
      log("PASS: duck ramp read-back = " .. v)
    elseif State.smoke_frame == 70 then
      audio.mute("sfx")
      if audio.bus("sfx") ~= 0 then
        error("USAGI_AUDIO_SMOKE: mute did not zero the bus")
      end
      audio.unmute("sfx")
      if audio.bus("sfx") <= 0 or audio.bus("sfx") >= 1 then
        error("USAGI_AUDIO_SMOKE: unmute did not restore")
      end
      log("PASS: mute/unmute persistence")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local b = audio.buses()
  -- Live meters: the ramp is visible as a shrinking bar.
  gfx.rect_fill(20, 40, 280 * b.music, 14, gfx.COLOR_GREEN)
  gfx.rect(20, 40, 280, 14, gfx.COLOR_WHITE)
  gfx.text("music bus " .. math.floor(b.music * 100) / 100, 20, 56, gfx.COLOR_WHITE)
  gfx.rect_fill(20, 90, 280 * b.sfx, 14, gfx.COLOR_ORANGE)
  gfx.rect(20, 90, 280, 14, gfx.COLOR_WHITE)
  gfx.text("sfx bus " .. math.floor(b.sfx * 100) / 100, 20, 106, gfx.COLOR_WHITE)
  gfx.text("1: duck music  2: restore  3: mute sfx", 20, 130, gfx.COLOR_WHITE)
  gfx.text("left/right: nudge sfx  Z: blip + smoke", 20, 140, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
