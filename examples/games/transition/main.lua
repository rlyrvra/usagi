-- name = transition demo
-- game_id = com.usagiengine.transition_demo

-- `effect.transition`: scene switches without a pop. The screen covers
-- (in-phase), holds covered (`opts.hold`), then reveals (out-phase) --
-- all at real time, so slow-mo never stretches a scene switch.
--   1 / BTN1 -> fade to black and back (hold = 0.4: the "swap" window)
--   2 / BTN2 -> wipe_left
--   3 / BTN3 -> wipe_down
--   4 / BTN4 -> iris centered on the hero
--   Z (BTN5) -> the real pattern: swap the scene UNDER the covered window
--   X (key)  -> effect.slow_mo(2, 0.2) mid-switch: transitions still finish
--
-- Poll effect.transition_covered() from _update; the scene table below
-- swaps exactly during the hold window.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.scene = 1
    State.swapped = false
    State.x, State.y = 160, 100
  end
end

local SCENES = {
  { name = "grass field", sky = gfx.COLOR_DARK_GREEN, ground = gfx.COLOR_GREEN },
  { name = "cave mouth", sky = gfx.COLOR_DARK_BLUE, ground = gfx.COLOR_DARK_PURPLE },
  { name = "sunset ridge", sky = gfx.COLOR_DARK_PURPLE, ground = gfx.COLOR_ORANGE },
}

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function switch_scene()
  State.scene = State.scene % #SCENES + 1
  State.swapped = true
  log("scene swapped UNDER the cover: " .. SCENES[State.scene].name)
end

function _update(dt)
  local dx, dy = 0, 0
  if input.held(input.LEFT) then dx = -1 elseif input.held(input.RIGHT) then dx = 1 end
  if input.held(input.UP) then dy = -1 elseif input.held(input.DOWN) then dy = 1 end
  State.x = util.clamp(State.x + dx * 50 * dt, 8, 312)
  State.y = util.clamp(State.y + dy * 50 * dt, 40, 160)

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.swapped = false
    effect.transition(0.5, "fade", gfx.COLOR_BLACK, { hold = 0.4 })
    log("fade: 0.5s in, 0.4s hold, 0.5s out")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.swapped = false
    effect.transition(0.6, "wipe_left", gfx.COLOR_RED, { hold = 0.3 })
    log("wipe_left: cover enters from the right")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.swapped = false
    effect.transition(0.6, "wipe_down", gfx.COLOR_BLUE, { hold = 0.3 })
    log("wipe_down: cover enters from the top")
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    State.swapped = false
    effect.transition(0.7, "iris", gfx.COLOR_BLACK, {
      hold = 0.3,
      iris = { x = State.x, y = State.y },
    })
    log("iris centered on the hero")
  end
  if input.pressed(input.BTN5) then
    -- The real scene-switch pattern: cover, swap under the hold, reveal.
    State.swapped = false
    effect.transition(0.4, "fade", gfx.COLOR_BLACK, { hold = 0.5 })
    log("fading for the swap...")
  end
  if input.key_pressed(input.KEY_X) then
    effect.slow_mo(2.0, 0.2)
    log("slow_mo(2, 0.2): the transition still finishes on schedule")
  end

  -- The swap: poll covered() every frame; fires once per transition.
  if effect.transition_covered() and not State.swapped then
    switch_scene()
  end
end

function _draw()
  local scene = SCENES[State.scene]
  gfx.clear(scene.sky)
  -- A ground strip and the hero so the wipe/iris reveal is obvious.
  gfx.rect_fill(0, 140, 320, 40, scene.ground)
  gfx.circ_fill(State.x, State.y, 6, gfx.COLOR_WHITE)
  gfx.rect_fill(State.x - 3, State.y + 6, 6, 10, gfx.COLOR_DARK_BLUE)

  gfx.text("scene: " .. scene.name, 4, 4, gfx.COLOR_WHITE)
  gfx.text("covered: " .. tostring(effect.transition_covered()), 4, 14,
    gfx.COLOR_LIGHT_GRAY)
  gfx.text("1: fade  2: wipe_left  3: wipe_down  4: iris  Z: swap  X: slow-mo",
    4, 24, gfx.COLOR_DARK_GRAY)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
