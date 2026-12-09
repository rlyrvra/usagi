-- Touch playground. Demonstrates both touch APIs:
--
--   1. input.touch(i) — stable 1-based finger slots with raw positions
--      (always live)
--   2. virtual on-screen buttons that inject into the action pipeline
--      (config-gated by show_touch_controls)
--
-- Finger slots never renumber: a finger keeps its slot while it is down,
-- and other fingers lifting never shift it. A new finger takes the lowest
-- free slot. Slots can gap, so loop 1..input.MAX_TOUCHES and guard each
-- read on the position result.
--
-- A yellow cursor moves with LEFT/RIGHT/UP/DOWN from any source:
-- keyboard, gamepad, or the virtual D-pad. BTN1 fires a sparkle burst.
-- Touching anywhere (web, native touchscreen) draws a raw circle at the
-- exact touch point — that's the raw API bypassing the overlay entirely.
--
-- Pause menu works via touch too: tapping the virtual START button toggles
-- it, and virtual LEFT/RIGHT/UP/DOWN/BTN1 navigate inside.
--
-- Globals survive live reload; locals do not. Stash mutable state in `State`.

State = State or {
  cursor_x = 0, cursor_y = 0,
  sparkles = {}, score = 0, t = 0,
  touches_seen = 0,
  ghosts = {},        -- {x, y, life, max_life, color, r0, r_speed}
}

local CURSOR_SPEED = 130
local CURSOR_HALF = 6

local function spawn_sparkles(x, y)
  for i = 1, 14 do
    local a = i / 14 * math.pi * 2
    local speed = 50 + math.random() * 50
    State.sparkles[#State.sparkles + 1] = {
      x = x, y = y,
      vx = math.cos(a) * speed, vy = math.sin(a) * speed,
      life = 1.0, color = math.random(9, 16),
    }
  end
  State.score = State.score + 1
end

local function add_ghost(x, y, color)
  State.ghosts[#State.ghosts + 1] = {
    x = x, y = y,
    life = 0.5, max_life = 0.5,
    color = color,
    r0 = 8, r_speed = 40,
  }
end

function _init()
  State.cursor_x = usagi.GAME_W / 2
  State.cursor_y = usagi.GAME_H / 2
  State.sparkles = {}
  State.score = 0
  State.t = 0
  State.touches_seen = 0
  State.ghosts = {}
end

function _update(dt)
  State.t = State.t + dt

  -- Cursor movement. Fires for keyboard, gamepad, AND virtual D-pad — all
  -- three sources union into the same action via the input pipeline.
  local dx, dy = 0, 0
  if input.held(input.LEFT)  then dx = dx - 1 end
  if input.held(input.RIGHT) then dx = dx + 1 end
  if input.held(input.UP)    then dy = dy - 1 end
  if input.held(input.DOWN)  then dy = dy + 1 end
  if dx ~= 0 and dy ~= 0 then
    local m = 1 / math.sqrt(2)
    dx, dy = dx * m, dy * m
  end
  State.cursor_x = util.clamp(State.cursor_x + dx * CURSOR_SPEED * dt,
    CURSOR_HALF, usagi.GAME_W - CURSOR_HALF)
  State.cursor_y = util.clamp(State.cursor_y + dy * CURSOR_SPEED * dt,
    CURSOR_HALF, usagi.GAME_H - CURSOR_HALF)

  -- BTN1 fires sparkles at the cursor.
  if input.pressed(input.BTN1) then
    spawn_sparkles(State.cursor_x, State.cursor_y)
  end

  -- Raw touch reads. Slots are 1-based and stable per finger: a finger
  -- keeps its slot while it is down, other fingers lifting never
  -- renumbers it, and an empty slot reads (nil, nil). Slots can gap, so
  -- loop 1..input.MAX_TOUCHES and guard on the position result, not on
  -- touch_count().
  --
  -- The release frame still reports the last position the finger had, so
  -- release ghosts spawn exactly where the finger left off — no caching
  -- needed on our side.
  --
  -- Note: InputSwallow masks touch_held / _pressed / _released while the
  -- pause menu is open or just closed, so a release during a pause exit
  -- is invisible to Lua. That matches mouse/key behavior and is correct.
  for i = 1, input.MAX_TOUCHES do
    local tx, ty = input.touch(i)

    if input.touch_pressed(i) then
      add_ghost(tx, ty, gfx.COLOR_GREEN)
    end

    if input.touch_released(i) then
      add_ghost(tx, ty, gfx.COLOR_RED)
    end
  end

  -- Advance sparkles with drag.
  for i = #State.sparkles, 1, -1 do
    local s = State.sparkles[i]
    s.life = s.life - dt
    s.x = s.x + s.vx * dt
    s.y = s.y + s.vy * dt
    s.vx = s.vx * (1 - dt * 3)
    s.vy = s.vy * (1 - dt * 3)
    if s.life <= 0 then table.remove(State.sparkles, i) end
  end

  -- Advance expanding ghosts.
  for i = #State.ghosts, 1, -1 do
    local g = State.ghosts[i]
    g.life = g.life - dt
    g.r0 = g.r0 + g.r_speed * dt
    if g.life <= 0 then table.remove(State.ghosts, i) end
  end

  local tc = input.touch_count()
  if tc > State.touches_seen then State.touches_seen = tc end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  -- Background grid.
  for x = 0, usagi.GAME_W, 16 do
    gfx.line(x, 0, x, usagi.GAME_H, gfx.COLOR_DARK_PURPLE, 0.35)
  end
  for y = 0, usagi.GAME_H, 16 do
    gfx.line(0, y, usagi.GAME_W, y, gfx.COLOR_DARK_PURPLE, 0.35)
  end

  -- Sparkles.
  for _, s in ipairs(State.sparkles) do
    gfx.circ_fill(s.x, s.y, 2, s.color, s.life)
  end

  -- Cursor: filled square with outline.
  local c = CURSOR_HALF
  gfx.rect_fill(State.cursor_x - c, State.cursor_y - c, c * 2, c * 2, gfx.COLOR_YELLOW)
  gfx.rect(State.cursor_x - c - 1, State.cursor_y - c - 1, c * 2 + 2, c * 2 + 2, gfx.COLOR_WHITE)

  -- Active finger slots: draw at every live touch position, with the slot
  -- label. This is the raw API — the finger does NOT need to be on a
  -- virtual button to show up. Slots can gap, so iterate all of them.
  local tc = input.touch_count()
  for i = 1, input.MAX_TOUCHES do
    local tx, ty = input.touch(i)
    if tx then
      local held = input.touch_held(i)
      local color = held and gfx.COLOR_WHITE or gfx.COLOR_LIGHT_GRAY
      gfx.circ_ex(tx, ty, 12, 2, color)
      gfx.circ_fill(tx, ty, 3, color)
      gfx.text(tostring(i), tx + 14, ty - 6, color)
    end
  end

  -- Expanding ring ghosts (green on press, red on release).
  for _, g in ipairs(State.ghosts) do
    gfx.circ_ex(g.x, g.y, g.r0, 2, g.color, g.life / g.max_life)
  end

  -- HUD panel.
  gfx.rect_fill(2, 2, 180, 62, gfx.COLOR_BLACK, 0.75)
  gfx.rect(2, 2, 180, 62, gfx.COLOR_WHITE)

  gfx.text("touch playground",   6,  6, gfx.COLOR_WHITE)
  gfx.text("score: " .. State.score, 6, 16, gfx.COLOR_LIGHT_GRAY)
  gfx.text("touches: " .. tc,    6, 26, gfx.COLOR_LIGHT_GRAY)
  gfx.text("peak: " .. State.touches_seen .. "/" .. input.MAX_TOUCHES,
           6, 36, gfx.COLOR_LIGHT_GRAY)
  gfx.text("BTN1: fire   START: pause", 6, 48, gfx.COLOR_DARK_GRAY)

  -- On-screen hint until the first touch arrives.
  if State.touches_seen == 0 then
    local hint = "tap screen (web / touch device)"
    local hw = usagi.measure_text(hint)
    gfx.text(hint, (usagi.GAME_W - hw) / 2, usagi.GAME_H - 18, gfx.COLOR_PEACH)
  end
end