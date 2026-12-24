-- name = timer demo

-- The `timer` subsystem: callback scheduling that rides the engine's
-- frame loop. Tickers run before `_update` with the same scaled dt, so
-- timers follow slow-mo and freeze under hitstop, exactly like game code.
--   1 / BTN1 -> timer.after(1.0): one shot, one second later
--   2 / BTN2 -> timer.after_frames(30): one shot, half a second later
--   3 / BTN3 -> timer.every(0.5, {count=4}): fires 4 times, removes itself
--   4 / BTN4 -> timer.pause_all() / resume_all() toggle
--   Z (BTN5) -> effect.slow_mo(1.5, 0.3): watch pending timers slow down
--
-- The on-screen log shows fires and the pending count (timer.count()).
-- Reload the file mid-run: pending timers survive the save (module
-- identity). The _init registration below is the documented pattern for
-- per-session timers: _init runs on boot and F5 only, never on reloads.

-- Helpers BEFORE _init: the timer callbacks below close over them. A
-- file-scope local defined after _init is not an upvalue of _init's
-- closure - the fired timer resolved 'log' as a GLOBAL and died on nil
-- two seconds in.
local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 6 then table.remove(State.log) end
  print(text)
end

local function fire(text)
  log(text .. "  (t=" .. string.format("%.2f", usagi.elapsed) .. ")")
end

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.rearmed then
    State.rearmed = true
    timer.after(2.0, function()
      log("session timer fired (registered in _init)")
    end)
  end
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    timer.after(1.0, function() fire("after(1.0)") end)
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    timer.after_frames(30, function() fire("after_frames(30)") end)
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    local n = 0
    timer.every(0.5, function()
      n = n + 1
      fire("every(0.5) fire " .. n)
    end, { count = 4 })
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    State.paused = not State.paused
    if State.paused then
      timer.pause_all()
      log("pause_all")
    else
      timer.resume_all()
      log("resume_all")
    end
  end
  if input.pressed(input.BTN5) then
    effect.slow_mo(1.5, 0.3)
    log("slow_mo(1.5, 0.3)")
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("timer subsystem", 4, 4, gfx.COLOR_WHITE)
  gfx.text("pending: " .. timer.count(), 4, 14, gfx.COLOR_WHITE)
  gfx.text("1/2/3: after/frames/every  4: pause toggle  Z: slow-mo", 4, 24,
    gfx.COLOR_DARK_GRAY)
  local btn = input.mapping_for(input.BTN1) or "?"
  gfx.text("BTN1 is " .. btn, 4, 34, gfx.COLOR_DARK_GRAY)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 48 + (i - 1) * 10, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
