-- name = Save Slots Demo
-- game_id = com.usagiengine.save_slots_demo

-- Save slots: `usagi.save(t, slot)` / `usagi.load(slot)` write named
-- saves next to the base save (`save-autosave.json` beside
-- `save.json` on desktop). Slot names match [a-z0-9_-]{1,32}.
--   1 / BTN1 -> save the run state to the base save
--   2 / BTN2 -> save to slot "autosave"
--   3 / BTN3 -> save to slot "checkpoint"
--   4 / BTN4 -> load: base save first, then autosave, then checkpoint
--   Z (BTN5) -> delete the base save
--   5 (key)  -> delete slot "checkpoint"
-- The screen lists usagi.save_slots() live; deleting a missing slot is a
-- no-op, and the game_id config keeps runs separated per game.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.runs = State.runs or 0
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 5 then table.remove(State.log) end
  print(text)
end

local function snapshot()
  State.runs = State.runs + 1
  return {
    run = State.runs,
    at = string.format("%.1f", usagi.elapsed),
    note = "the whole table shares the base save's shape rules",
  }
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    usagi.save(snapshot())
    log("saved base (run " .. State.runs .. ")")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    usagi.save(snapshot(), "autosave")
    log("saved slot 'autosave'")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    usagi.save(snapshot(), "checkpoint")
    log("saved slot 'checkpoint'")
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    local base = usagi.load()
    local auto = usagi.load("autosave")
    local check = usagi.load("checkpoint")
    if base then log("base: run " .. base.run) end
    if auto then log("autosave: run " .. auto.run) end
    if check then log("checkpoint: run " .. check.run) end
    if not base and not auto and not check then
      log("nothing saved yet")
    end
  end
  if input.pressed(input.BTN5) then
    usagi.save_delete() -- nil deletes the base save; nil-safe
    log("deleted base save")
  end
  if input.key_pressed(input.KEY_5) then
    usagi.save_delete("checkpoint")
    log("deleted slot 'checkpoint'")
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("save slots", 4, 4, gfx.COLOR_WHITE)
  gfx.text("1: save base  2: autosave  3: checkpoint  4: load all", 4, 14,
    gfx.COLOR_DARK_GRAY)
  gfx.text("Z: delete base  5: delete checkpoint", 4, 24, gfx.COLOR_DARK_GRAY)

  local slots = usagi.save_slots()
  gfx.text("slots: " .. (#slots > 0 and table.concat(slots, ", ") or "(none)"),
    4, 40, gfx.COLOR_LIGHT_GRAY)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
