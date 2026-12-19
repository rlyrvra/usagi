-- main.lua
-- Live reload demo. Run with:
--
--   usagi dev examples/systems/live_reload_demo/main.lua
--
-- then edit enemy.lua / slogan.lua while the game runs and save. See
-- README.md in this folder for the walk-through of every mechanic.
--
-- The rules this file follows (they are the manual's "Writing
-- Reload-Friendly Scripts" rules):
--   * Top level only DECLARES: requires, locals, data reads, and exactly one
--     intentional mutation (the reload counter below -- it is the demo).
--   * Mutable state lives in `State`, created with `State = State or {}`
--     and grown with `State.x = State.x or default`, so a mid-session field
--     addition does not wipe anything.
--   * `_init` runs once (boot + F5 reset), never on save-triggered reloads.
--   * The class lives in its own module (enemy.lua).

local Enemy = require("enemy")
local slogan = require("slogan")
local Live = require("live")

-- The reload counter. Top-level code re-runs on every save, so this counts
-- how many times your edits were applied this session. State survives.
State = State or {}
State.reloads = (State.reloads or 0) + 1

-- Same-label menu registration REPLACES the entry: whatever you save, the
-- pause menu (Esc / P) holds exactly one "poke" row. Before replace-by-label
-- existed, every save appended a duplicate until the 3-item cap errored.
usagi.menu_item("poke", function()
  State.pokes = (State.pokes or 0) + 1
  print("poke #" .. State.pokes)
  return true
end)

function _init()
  -- _init runs on boot and on F5 only. If a save-triggered reload ever
  -- called it, spawned_at would change; the header line proves it does not.
  State.spawned_at = 0
  State.enemies = {}
  for i = 1, 3 do
    State.enemies[i] = Enemy.new(i * 60, 30 + i * 14)
  end
end

function _update(dt)
  for _, e in ipairs(State.enemies or {}) do
    e:step(dt)
  end
  -- The runtime-field module re-derives its snapshot every frame; after a
  -- save the wrapper rewired its functions onto the live module table, so
  -- this write is visible to every pre-save reference (the `live:` line).
  Live.refresh()
  State.live_damage = Live.damage
  State.live_ticks = Live.ticks
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  local y = 6
  local function line(s)
    gfx.text(s, 4, y, gfx.COLOR_WHITE)
    y = y + 10
  end

  line("reload #" .. State.reloads .. "  spawned_at=" .. tostring(State.spawned_at))
  line(slogan)
  line("Enemy.VERSION=" .. tostring(Enemy.VERSION)
    .. "  TUNING.speed=" .. tostring(Enemy.TUNING.speed))
  line("Enemy.TUNING.legacy=" .. tostring(Enemy.TUNING.legacy)
    .. "  Enemy.LEGACY=" .. tostring(Enemy.LEGACY))
  line("Enemy.EXTRA=" .. tostring(Enemy.EXTRA))
  for i, e in ipairs(State.enemies or {}) do
    line(i .. ": " .. e:describe())
  end
  line("live: damage=" .. tostring(State.live_damage)
    .. "  ticks=" .. tostring(State.live_ticks))
  line("pokes=" .. tostring(State.pokes or 0))
end
