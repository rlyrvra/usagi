-- name = fixed step demo
-- fixed_update = 1/60

-- The `fixed_update` config: an opt-in fixed timestep for the game loop
-- (docs/0003 P2.11). This project sets it in frontmatter; `usagi.conf`
-- works too and follows the usual precedence:
--
--   fixed_update = 1/60      -- seconds per _update step; unset = variable dt
--
-- The value accepts decimal seconds (`0.0166`) or a fraction (`1/60`).
-- What changes when it is set:
--   _update(dt)  runs N times per rendered frame and dt is EXACTLY the
--                step; the engine-shipped subsystems (timer, tween, ...)
--                step with it -- timer.after(2) fires after 120 steps no
--                matter what the frame rate does.
--   _draw(dt, alpha)  gains a second argument: the leftover-accumulator
--                fraction (0..1) for prev + (curr - prev) * alpha drawing.
--   A pathological frame runs at most 5 steps (the MAX_STEPS cap) and
--   drops the remainder with a one-time warning -- no spiral of death.
-- What does NOT change: hitstop and the pause menu still freeze
-- everything, slow-mo scales the accumulator (BTN2), `usagi.elapsed`
-- stays wall-clock, and real-time effects (effect.transition, input
-- rumble) keep counting real seconds.
--
-- Games that already roll their own fixed timestep inside _update keep
-- their loop by simply not setting the key: the default path is today's
-- variable-dt loop, bit for bit.
--
-- The demo: two balls cross the screen at the same constant speed.
-- Ball A draws at its step position; ball B draws with the alpha
-- interpolation. On a 60 Hz display both overlap (every frame runs
-- exactly one 1/60 step, alpha stays ~0). The gap appears when the
-- display rate and the step disagree -- a 144 Hz monitor (most frames
-- run 0 steps, alpha ~0.4) or dropped frames -- and that is exactly
-- what alpha buys: B stays smooth while A stutters in step-sized hops.
-- BTN1 fires a 2-second stepped timer so you can watch the game clock;
-- the HUD shows steps/second, both clocks, and the live alpha.

-- Helper BEFORE _init: the timer callback below closes over it. A
-- file-scope local defined after _init is not an upvalue of _init's
-- closure - the call resolved as a GLOBAL and the fired timer died on a
-- nil 'log' two game-seconds in.
local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

function _init()
  State = State or {}
  State.log = State.log or {}
  State.x = 0
  State.px = 0
  State.game_t = 0
  State.steps_per_second = 0
  State.steps_this_second = 0
  State.second_mark = 0
  if not State.rearmed then
    State.rearmed = true
    -- Stepped clock: timers tick once per fixed step, so this fires
    -- after 120 steps at 1/60 -- two GAME seconds, independent of fps.
    timer.after(2.0, function()
      log("stepped timer fired (2.0 game seconds)")
    end)
  end
end

function _update(dt)
  -- dt is exactly the configured step, every call.
  State.game_t = State.game_t + dt

  -- Constant-speed motion integrated per step.
  State.px = State.x
  State.x = (State.x + 96 * dt) % (usagi.GAME_W + 16)

  -- Steps per wall second: reads ~60 on any display that keeps up.
  State.steps_this_second = State.steps_this_second + 1
  if usagi.elapsed - State.second_mark >= 1.0 then
    State.steps_per_second = State.steps_this_second
    State.steps_this_second = 0
    State.second_mark = usagi.elapsed
  end

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    timer.after(2.0, function()
      log("stepped timer fired (2.0 game seconds)")
    end)
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    effect.slow_mo(1.5, 0.3)
    log("slow_mo(1.5, 0.3): the accumulator input scales too")
  end
end

function _draw(dt, alpha)
  -- alpha = leftover accumulator / step (0..1). The variable-dt default
  -- keeps today's one-argument _draw, so a game that opts out never
  -- sees this argument.
  local a = alpha or 0
  -- prev + (curr - prev) * alpha: the classic fixed-timestep render.
  local ix = State.px + (State.x - State.px) * a

  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("fixed_update = 1/60", 4, 4, gfx.COLOR_WHITE)
  gfx.text(("update dt %.6f  alpha %.3f"):format(dt, a), 4, 14, gfx.COLOR_WHITE)
  gfx.text(("steps/sec %d   game %.2fs  wall %.2fs")
    :format(State.steps_per_second, State.game_t, usagi.elapsed), 4, 24,
    gfx.COLOR_WHITE)
  gfx.text("1: timer  2: slow-mo", 4, 34, gfx.COLOR_DARK_GRAY)

  -- Ball A: raw step position (stutters when the frame rate disagrees).
  gfx.rect_fill(State.x, 70, 10, 10, gfx.COLOR_RED)
  gfx.text("A: step pos", State.x + 14, 72, gfx.COLOR_RED)
  -- Ball B: alpha-interpolated (smooth across the same steps).
  gfx.rect_fill(ix, 94, 10, 10, gfx.COLOR_GREEN)
  gfx.text("B: + alpha", ix + 14, 96, gfx.COLOR_GREEN)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 118 + (i - 1) * 10, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
