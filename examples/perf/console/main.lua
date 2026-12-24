-- name = console + profiler demo

-- The dev console (Ctrl+~) and the `~` profiler overlay, end to end:
-- the REPL mutates live state, `/commands` resolve State keys (reload-safe),
-- print lands in the scrollback on dev builds, and the profiler shows the
-- section times + counters while it samples.
--   Ctrl+~  -> toggle the console (type lines; Up/Down history)
--   ~       -> cycle off -> FPS -> profiler -> off
--   BTN1 / 1 -> spawn a burst of prints (the scrollback demo)
--   BTN2 / 2 -> toggle busy work so the profiler's update section moves
--
-- Smoke: USAGI_CONSOLE_SMOKE=1 runs frames and verifies the command keys
-- resolve the way /commands do (State[key] is a function), then drives one
-- heal. The eval seam itself is exercised headlessly in
-- core/api/tests/console.rs; the console UI is a human tool.

-- State exists at file top: the State.heal / State.hurt command handlers
-- below are TOP-LEVEL definitions that index State at exec time (before
-- _init ever runs). Defining State only inside _init made the two handler
-- definitions crash the chunk load.
State = State or {}

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.hp = 10
    State.busy = false
    -- Reload-safe command registration: string keys, not closures.
    usagi.console_cmd("heal", "heal")
    usagi.console_cmd("hurt", "hurt")
    State.smoke = (os.getenv("USAGI_CONSOLE_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.smoke_result = nil
  end
end

function State.heal(n)
  State.hp = math.min(100, State.hp + (tonumber(n) or 1))
  print("healed to " .. State.hp)
end

function State.hurt(n)
  State.hp = math.max(0, State.hp - (tonumber(n) or 1))
  print("hurt to " .. State.hp)
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function busy_work()
  -- Fake work: enough math to show up in the update section.
  local x = 0
  for i = 1, 200000 do
    x = x + math.sqrt(i) * 0.0001
  end
  return x
end

function _update(dt)
  if State.busy then
    busy_work()
  end
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    print("burst", os.time(), State.hp)
    log("printed a burst; open the console to see it")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.busy = not State.busy
    log("busy work " .. (State.busy and "on" or "off"))
  end

  -- Smoke self-run: the /command contract from the Lua side - the stored
  -- key resolves to a callable and the argument reaches it as a string.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 10 then
      local f = State["heal"] -- exactly what the console resolves
      if type(f) ~= "function" then
        error("USAGI_CONSOLE_SMOKE: State['heal'] is " .. type(f) .. ", not a function")
      end
      f("77") -- the console calls f("77") for /heal 77
      if State.hp ~= 77 then
        error("USAGI_CONSOLE_SMOKE: heal did not land, hp=" .. State.hp)
      end
      log("PASS: /heal path resolved and applied")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("hp " .. State.hp, 4, 4, gfx.COLOR_RED)
  gfx.text("Ctrl+~: console   ~: profiler", 4, 14, gfx.COLOR_WHITE)
  gfx.text("1: print burst  2: busy work", 4, 24, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
