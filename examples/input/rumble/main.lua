-- name = rumble demo

-- `input.rumble`: gamepad vibration, enhancement-only. Without a gamepad
-- (or on web/Android/macOS) every call returns false and nothing happens
-- -- that IS the contract: rumble enriches, never gates gameplay.
--   BTN1 / 1 -> light rumble (0.3, 0.15s)
--   BTN2 / 2 -> heavy rumble (1.0, 0.4s)
--   BTN3 / 3 -> long low rumble (0.2, 1.2s)
--   BTN4 / 4 -> input.rumble_stop()
-- The screen prints the last call's return so the boolean contract is
-- visible on every platform.

function _init()
  State = State or {}
  State.log = State.log or {}
end

local function try_rumble(label, strength, duration)
  local queued = input.rumble(strength, duration)
  local line = label .. ": rumble(" .. strength .. ", " .. duration .. ") -> "
    .. tostring(queued)
  table.insert(State.log, 1, line)
  if #State.log > 5 then table.remove(State.log) end
  print(line)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    try_rumble("light", 0.3, 0.15)
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    try_rumble("heavy", 1.0, 0.4)
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    try_rumble("long", 0.2, 1.2)
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    local stopped = input.rumble_stop()
    table.insert(State.log, 1, "rumble_stop() -> " .. tostring(stopped))
    if #State.log > 5 then table.remove(State.log) end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("input.rumble demo", 4, 4, gfx.COLOR_WHITE)
  gfx.text("connect a gamepad (desktop Windows/Linux) and press buttons",
    4, 14, gfx.COLOR_DARK_GRAY)
  gfx.text("1: light  2: heavy  3: long  4: stop", 4, 24, gfx.COLOR_LIGHT_GRAY)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 44 + (i - 1) * 10, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
