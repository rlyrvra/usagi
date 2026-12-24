-- name = anim demo

-- The `anim` subsystem: sprite-clip machines on the engine's frame loop.
-- Tickers run after `tween` and before `_update` with the same scaled dt,
-- so animations follow slow-mo and freeze under hitstop like everything
-- else. The sheet ships with this example: a 4-direction walker
-- (indices 1-8) and a one-shot explosion (21-24), one digit per frame so
-- you can see which cell plays.
--   Arrows / d-pad -> walk in a direction (idle stops)
--   1 / BTN1       -> play the explosion at the walker's spot (one-shot,
--                     on_complete = "boom_done" fires once)
--   2 / BTN2       -> effect.hitstop(0.4): the walker freezes mid-stride
--   3 / BTN3       -> toggle the walker between auto-ticked (the seam
--                     advances it) and manual (this file calls
--                     anim.update) -- both patterns side by side
--
-- Reload mid-run: machines live in State, so playback position survives;
-- F5 resets.

-- State exists before _init so the top-level on_complete handler below can
-- attach to it (the machine resolves the key against its owner at fire
-- time, and its owner is State).
State = State or {}

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.x, State.y = 152, 76
    State.dir = "down"
    State.manual = false
    State.boom = nil
    State.player_anim = anim.new_machine({
      idle_down = { frames = { 1 }, fps = 2, loop = true },
      walk_down = { frames = { 1, 2 }, fps = 6, loop = true },
      walk_right = { frames = { 3, 4 }, fps = 6, loop = true },
      walk_up = { frames = { 5, 6 }, fps = 6, loop = true },
      walk_left = { frames = { 7, 8 }, fps = 6, loop = true },
      boom = {
        frames = { 21, 22, 23, 24 },
        fps = 14,
        loop = false,
        on_complete = "boom_done", -- State key, resolved at fire time
      },
    })
    anim.play(State.player_anim, "idle_down")
    anim.auto(State.player_anim) -- the seam advances it
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local SPEED = 40

local function clip_for(dir, moving)
  if not moving then
    if dir == "down" then return "idle_down" end
    -- Walking clips double as idle placeholders for the other directions.
    return "walk_" .. dir
  end
  return "walk_" .. dir
end

function _update(dt)
  local dx, dy = 0, 0
  if input.held(input.LEFT) then dx = -1 elseif input.held(input.RIGHT) then dx = 1 end
  if input.held(input.UP) then dy = -1 elseif input.held(input.DOWN) then dy = 1 end

  local moving = (dx ~= 0 or dy ~= 0)
  if moving then
    State.x = util.clamp(State.x + dx * SPEED * dt, 8, 312)
    State.y = util.clamp(State.y + dy * SPEED * dt, 24, 156)
    State.dir = dy > 0 and "down" or dy < 0 and "up"
      or dx > 0 and "right" or "left"
  end

  -- Restart only when the direction actually changes (anim.play resets to
  -- frame 1; re-calling it every frame would freeze the walk cycle).
  local want = clip_for(State.dir, moving)
  local current = State.player_anim.current
  if current ~= want then
    anim.play(State.player_anim, want)
  end

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.boom = anim.new_machine({
      boom = { frames = { 21, 22, 23, 24 }, fps = 14, loop = false,
               on_complete = "boom_done" },
    })
    anim.play(State.boom, "boom", State) -- owner = State for the key
    anim.auto(State.boom)
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    effect.hitstop(0.4)
    log("hitstop(0.4)")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.manual = not State.manual
    if State.manual then
      anim.halt(State.player_anim)
      log("manual: anim.update in this file")
    else
      anim.auto(State.player_anim)
      log("auto: the seam advances it")
    end
  end

  if State.manual then
    anim.update(State.player_anim, dt) -- the manual pattern
  end
end

-- on_complete target: the explosion calls State.boom_done when it ends.
-- It must live ON State (the machine's owner), not as a bare global: the
-- key resolves against the owner table at fire time, and a global is not
-- a field of State.
function State.boom_done()
  log("explosion finished (on_complete fired)")
  anim.halt(State.boom)
  State.boom = nil
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("anim subsystem", 4, 4, gfx.COLOR_WHITE)
  gfx.text("arrows: walk  1: boom  2: hitstop  3: auto/manual", 4, 14,
    gfx.COLOR_DARK_GRAY)
  gfx.text("mode: " .. (State.manual and "manual" or "auto")
    .. "  frame: " .. tostring(anim.frame(State.player_anim))
    .. "  boom: " .. (State.boom and tostring(anim.frame(State.boom)) or "-"),
    4, 24, gfx.COLOR_LIGHT_GRAY)

  -- The walker: machines return gfx.spr indices directly.
  gfx.spr(anim.frame(State.player_anim), State.x, State.y)

  -- The one-shot, drawn while it plays (anim.done flips true on the last
  -- frame; the on_complete hook clears State.boom right after).
  if State.boom then
    gfx.spr(anim.frame(State.boom), State.x - 4, State.y - 4)
  end

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 168 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
