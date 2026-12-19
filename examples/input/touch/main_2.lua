-- Touch Physics Playground
--
-- Exercises the full input.touch family:
--   input.MAX_TOUCHES, input.touch_count, input.touch,
--   input.touch_pressed, input.touch_held, input.touch_released
--
-- Grab a ball, drag it around, let go. Throw velocity is smoothed from
-- your finger's recent motion so a quick flick hurls the ball and a
-- gentle placement drops it. Falls back to the mouse on non-touch
-- devices (mouse emulation on web is suppressed automatically).

-- ---------------------------------------------------------------- tuning
local GRAVITY               = 900      -- px/s²
local RESTITUTION           = 0.82     -- wall bounce energy retained
local AIR_DRAG              = 0.999    -- per-frame horizontal/vertical drag
local FLOOR_FRICTION        = 0.97     -- extra friction when touching the floor
local SLEEP_VY              = 20       -- |vy| below this on floor → settle

local MAX_THROW_V           = 1500     -- cap on instantaneous finger velocity
local VEL_SMOOTH            = 0.6      -- 0 = old velocity only, 1 = new only
local GRAB_PADDING          = 14       -- extra hit radius beyond ball.r

local TRAIL_MAX_AGE         = 0.15     -- seconds
local TRAIL_MAX_POINTS      = 8
local TRAIL_SPEED_THRESHOLD = 100      -- px/s; below this the ball is "at rest"

local BALL_COLORS = {
  gfx.COLOR_RED,   gfx.COLOR_ORANGE, gfx.COLOR_YELLOW, gfx.COLOR_GREEN,
  gfx.COLOR_BLUE,  gfx.COLOR_INDIGO, gfx.COLOR_PINK,   gfx.COLOR_PEACH,
}

-- ---------------------------------------------------------------- init

function _init()
  State = State or {}                -- survives live reload

  -- Seed balls only on fresh start (not every live reload)
  if not State.balls or #State.balls == 0 then
    State.balls = {}
    for i = 1, 6 do
      State.balls[#State.balls + 1] = {
        x      = usagi.GAME_W * (i / 7),
        y      = 40 + (i % 3) * 25,
        vx     = (i - 3) * 20,
        vy     = 0,
        r      = 12 + i,                                  -- 13..18 px
        color  = BALL_COLORS[(i - 1) % #BALL_COLORS + 1],
        grab   = nil,                                     -- touch idx | "mouse" | nil
        trail  = {},
      }
    end
  end

  -- Clear any stale grab state (defensive on Reset / F5)
  for _, b in ipairs(State.balls) do b.grab = nil end

  effect.stop()
end

-- ---------------------------------------------------------------- pointers
--
-- Collect every pointer active *this frame*, unified across touch and
-- (fallback) mouse. Returns:
--
--   pointers         list of { id, x, y, pressed, held, released }
--   touch_present    true iff any touch fired this frame; when true the
--                    mouse fallback is suppressed (web fires both on tap)

local function collect_pointers()
  local pointers, touch_present = {}, false

  for i = 0, input.MAX_TOUCHES - 1 do
    local pressed  = input.touch_pressed(i)
    local held     = input.touch_held(i)
    local released = input.touch_released(i)
    if pressed or held or released then
      touch_present = true
      local x, y = input.touch(i)
      pointers[#pointers + 1] = {
        id = i, x = x or 0, y = y or 0,
        pressed = pressed, held = held, released = released,
      }
    end
  end

  if not touch_present then
    local mp = input.mouse_pressed(input.MOUSE_LEFT)
    local mh = input.mouse_held(input.MOUSE_LEFT)
    local mr = input.mouse_released(input.MOUSE_LEFT)
    if mp or mh or mr then
      local mx, my = input.mouse()
      pointers[#pointers + 1] = {
        id = "mouse", x = mx, y = my,
        pressed = mp, held = mh, released = mr,
      }
    end
  end

  return pointers, touch_present
end

-- ---------------------------------------------------------------- helpers

local function find_ball_at(x, y)
  local best, best_d = nil, math.huge
  for _, b in ipairs(State.balls) do
    if b.grab == nil then
      local dx, dy = b.x - x, b.y - y
      local d2 = dx * dx + dy * dy
      local grab_r = b.r + GRAB_PADDING
      if d2 < grab_r * grab_r and d2 < best_d then
        best, best_d = b, d2
      end
    end
  end
  return best
end

-- ---------------------------------------------------------------- update

function _update(dt)
  dt = math.max(dt, 1e-4)
  dt = math.min(dt, 1 / 30)         -- clamp hitches so physics stays sane

  local pointers = collect_pointers()

  -- Build a set of pointers that are actively held this frame.
  -- Balls whose grabber isn't in this set are released (or were never
  -- grabbed). This also handles the edge case where a touch vanishes
  -- without our loop seeing a `released` flag.
  local held_ids = {}
  for _, p in ipairs(pointers) do
    if p.held then held_ids[p.id] = true end
  end
  for _, b in ipairs(State.balls) do
    if b.grab ~= nil and not held_ids[b.grab] then
      b.grab = nil                  -- velocity from last held frame is kept
    end
  end

  -- PRESSED: grab the nearest ball under each fresh pointer.
  -- (Note: pressed and held can both be true on the press frame.)
  for _, p in ipairs(pointers) do
    if p.pressed then
      local b = find_ball_at(p.x, p.y)
      if b then
        b.grab = p.id
        b.trail = {}
        b.x = util.clamp(p.x, b.r, usagi.GAME_W - b.r)
        b.y = util.clamp(p.y, b.r, usagi.GAME_H - b.r)
        b.vx, b.vy = 0, 0
      end
    end
  end

  -- HELD: follow the finger, smooth the velocity into a throw.
  for _, p in ipairs(pointers) do
    if p.held then
      for _, b in ipairs(State.balls) do
        if b.grab == p.id then
          local tx = util.clamp(p.x, b.r, usagi.GAME_W - b.r)
          local ty = util.clamp(p.y, b.r, usagi.GAME_H - b.r)
          local nvx = (tx - b.x) / dt
          local nvy = (ty - b.y) / dt

          -- Cap so a single-frame jump can't teleport the ball into orbit.
          local mag = math.sqrt(nvx * nvx + nvy * nvy)
          if mag > MAX_THROW_V then
            local k = MAX_THROW_V / mag
            nvx, nvy = nvx * k, nvy * k
          end

          -- Blend so a gentle drag → gentle throw, a flick → a hard throw.
          b.vx = b.vx * (1 - VEL_SMOOTH) + nvx * VEL_SMOOTH
          b.vy = b.vy * (1 - VEL_SMOOTH) + nvy * VEL_SMOOTH
          b.x, b.y = tx, ty
          break
        end
      end
    end
  end

  -- Physics for free balls.
  for _, b in ipairs(State.balls) do
    if b.grab == nil then
      b.vy = b.vy + GRAVITY * dt
      b.x  = b.x + b.vx * dt
      b.y  = b.y + b.vy * dt

      if b.x - b.r < 0 then
        b.x, b.vx = b.r, -b.vx * RESTITUTION
      elseif b.x + b.r > usagi.GAME_W then
        b.x, b.vx = usagi.GAME_W - b.r, -b.vx * RESTITUTION
      end
      if b.y - b.r < 0 then
        b.y, b.vy = b.r, -b.vy * RESTITUTION
      elseif b.y + b.r > usagi.GAME_H then
        b.y = usagi.GAME_H - b.r
        b.vy = -b.vy * RESTITUTION
        b.vx = b.vx * FLOOR_FRICTION
        if math.abs(b.vy) < SLEEP_VY then b.vy = 0 end
      end

      b.vx = b.vx * AIR_DRAG
      b.vy = b.vy * AIR_DRAG
    end
  end

  -- Ball-ball collisions (grabbed balls pass through — infinite mass, kept
  -- simple for a demo).
  for i = 1, #State.balls do
    for j = i + 1, #State.balls do
      local a, b = State.balls[i], State.balls[j]
      if a.grab == nil and b.grab == nil then
        local dx, dy = b.x - a.x, b.y - a.y
        local d2 = dx * dx + dy * dy
        local min_d = a.r + b.r
        if d2 < min_d * min_d and d2 > 1e-6 then
          local d = math.sqrt(d2)
          local nx, ny = dx / d, dy / d
          local overlap = min_d - d
          a.x, a.y = a.x - nx * overlap * 0.5, a.y - ny * overlap * 0.5
          b.x, b.y = b.x + nx * overlap * 0.5, b.y + ny * overlap * 0.5
          local dvn = (b.vx - a.vx) * nx + (b.vy - a.vy) * ny
          if dvn < 0 then
            local imp = -(1 + RESTITUTION) * dvn * 0.5
            a.vx, a.vy = a.vx - imp * nx, a.vy - imp * ny
            b.vx, b.vy = b.vx + imp * nx, b.vy + imp * ny
          end
        end
      end
    end
  end

  -- Trail: only free balls emit points; all balls age out.
  for _, b in ipairs(State.balls) do
    if b.grab == nil then
      local speed = math.sqrt(b.vx * b.vx + b.vy * b.vy)
      if speed > TRAIL_SPEED_THRESHOLD then
        table.insert(b.trail, 1, { x = b.x, y = b.y, age = 0 })
        while #b.trail > TRAIL_MAX_POINTS do table.remove(b.trail) end
      end
    end
    for i = #b.trail, 1, -1 do
      b.trail[i].age = b.trail[i].age + dt
      if b.trail[i].age > TRAIL_MAX_AGE then table.remove(b.trail, i) end
    end
  end
end

-- ---------------------------------------------------------------- draw

local function draw_hud(touch_present)
  gfx.text("TOUCH PHYSICS", 4, 4, gfx.COLOR_WHITE)
  gfx.text("touch_count = " .. input.touch_count(), 4, 16, gfx.COLOR_LIGHT_GRAY)

  local y, shown = 30, 0

  -- Per-touch state lines (P / H / R flags). One touch can show more than
  -- one flag on the frame it transitions (pressed often coincides with held).
  for i = 0, input.MAX_TOUCHES - 1 do
    local pressed  = input.touch_pressed(i)
    local held     = input.touch_held(i)
    local released = input.touch_released(i)
    if pressed or held or released then
      local tx, ty = input.touch(i)
      local flags = (pressed and "P" or "") .. (held and "H" or "")
                    .. (released and "R" or "")
      gfx.text(string.format("T%d %4d,%3d [%s]", i, tx or 0, ty or 0, flags),
               4, y, gfx.COLOR_YELLOW)
      y = y + 10
      shown = shown + 1
      if shown >= 5 then break end
    end
  end

  if shown == 0 then
    gfx.text("Touch a ball to grab, release to throw", 4, y, gfx.COLOR_DARK_GRAY)
    gfx.text("(mouse works on desktop)", 4, y + 10, gfx.COLOR_DARK_GRAY)
    y = y + 22
  end

  -- Mouse state — only rendered when no touch is active this frame
  -- (avoids double-reporting on web, where taps fire both).
  if not touch_present and input.mouse_over() then
    local mx, my = input.mouse()
    local mp = input.mouse_pressed(input.MOUSE_LEFT)
    local mh = input.mouse_held(input.MOUSE_LEFT)
    local mr = input.mouse_released(input.MOUSE_LEFT)
    local flags = (mp and "P" or "") .. (mh and "H" or "") .. (mr and "R" or "")
    gfx.text(string.format("Mouse %4d,%3d [%s]", mx, my, flags),
             4, y, gfx.COLOR_GREEN)
  end
end

local function draw_touch_indicators()
  for i = 0, input.MAX_TOUCHES - 1 do
    local pressed  = input.touch_pressed(i)
    local held     = input.touch_held(i)
    local released = input.touch_released(i)
    if pressed or held or released then
      local tx, ty = input.touch(i)
      if tx then
        if pressed then
          gfx.circ_fill(tx, ty, 12, gfx.COLOR_TRUE_WHITE, 0.35)
          gfx.circ_ex(tx, ty, 14, 2, gfx.COLOR_TRUE_WHITE, 1.0)
          gfx.circ_fill(tx, ty, 4, gfx.COLOR_YELLOW, 1.0)
        elseif held then
          gfx.circ_ex(tx, ty, 12, 1, gfx.COLOR_YELLOW, 1.0)
          gfx.circ_fill(tx, ty, 3, gfx.COLOR_YELLOW, 0.8)
        elseif released then
          gfx.circ_ex(tx, ty, 16, 2, gfx.COLOR_ORANGE, 0.8)
        end
      end
    end
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(0, usagi.GAME_H - 4, usagi.GAME_W, 4, gfx.COLOR_DARK_GRAY)

  for _, b in ipairs(State.balls) do
    for _, t in ipairs(b.trail) do
      local p = 1 - t.age / TRAIL_MAX_AGE
      gfx.circ_fill(t.x, t.y, b.r * p, b.color, p * 0.4)
    end
  end

  for _, b in ipairs(State.balls) do
    if b.grab ~= nil then
      gfx.circ_fill(b.x, b.y, b.r + 5, gfx.COLOR_TRUE_WHITE, 0.25)
    end
    gfx.circ_fill(b.x, b.y, b.r, b.color, 1.0)
    gfx.circ_ex(b.x, b.y, b.r, 1, gfx.COLOR_WHITE, 1.0)
  end

  draw_touch_indicators()

  local _, touch_present = collect_pointers()
  draw_hud(touch_present)
end