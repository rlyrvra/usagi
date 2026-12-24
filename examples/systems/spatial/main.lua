-- name = spatial demo

-- The `spatial` subsystem: uniform-grid broad phase for hundreds of
-- movers. Pull-based -- the grid costs nothing unless you call it.
--   1 / BTN1 -> spawn a swarm of 200 movers (rect bodies)
--   2 / BTN2 -> clear the grid
--   3 / BTN3 -> toggle a sweeping query rect
--   Mouse    -> a 48x48 query under the cursor; candidates glow green,
--               refined overlaps glow yellow (the caller refines)
--
-- Watch the candidate count vs the refined count: broad phase is cheap
-- and slightly generous, the overlap check is the caller's job.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.grid = spatial.new(32, 32)
    State.movers = {}
    State.next_id = 1
    State.sweep_on = false
    State.mx, State.my = 160, 90
    State.candidates = {}
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function spawn_one()
  local id = State.next_id
  State.next_id = id + 1
  local m = {
    x = math.random(4, 314),
    y = math.random(22, 172),
    vx = (math.random() - 0.5) * 60,
    vy = (math.random() - 0.5) * 60,
    id = id,
  }
  State.movers[id] = m
  spatial.insert(State.grid, id, m.x, m.y, 6, 6)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    for _ = 1, 200 do
      spawn_one()
    end
    log("spawned 200 (total " .. spatial.count(State.grid) .. ")")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.movers = {}
    State.grid = spatial.new(32, 32)
    log("cleared")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.sweep_on = not State.sweep_on
    log("sweep " .. (State.sweep_on and "on" or "off"))
  end

  -- Movers bounce; spatial.move keeps the cells in sync (O(cells touched)).
  for id, m in pairs(State.movers) do
    m.x = m.x + m.vx * dt
    m.y = m.y + m.vy * dt
    if m.x < 2 or m.x > 314 then
      m.vx = -m.vx
      m.x = util.clamp(m.x, 2, 314)
    end
    if m.y < 22 or m.y > 174 then
      m.vy = -m.vy
      m.y = util.clamp(m.y, 22, 174)
    end
    spatial.move(State.grid, id, m.x, m.y)
  end

  -- Query under the cursor, once per frame. Candidates = broad phase;
  -- the refined overlap check is the caller's job. input.mouse() returns
  -- the (x, y) pair - the old input.mouse_x / input.mouse_y calls never
  -- existed and died on a nil field.
  State.mx, State.my = input.mouse()
  State.candidates = spatial.query_rect(State.grid, {
    x = State.mx - 24, y = State.my - 24, w = 48, h = 48,
  })
  State.refined = 0
  for _, id in ipairs(State.candidates) do
    local m = State.movers[id]
    if m
      and util.rect_overlap(
        { x = State.mx - 24, y = State.my - 24, w = 48, h = 48 },
        { x = m.x, y = m.y, w = 6, h = 6 }
      )
    then
      State.refined = State.refined + 1
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("spatial broad phase", 4, 4, gfx.COLOR_WHITE)
  gfx.text("bodies: " .. spatial.count(State.grid)
    .. "  candidates: " .. #State.candidates
    .. "  refined: " .. State.refined, 4, 14, gfx.COLOR_LIGHT_GRAY)
  gfx.text("1: swarm  2: clear  3: sweep  mouse: query", 4, 24,
    gfx.COLOR_DARK_GRAY)

  -- The sweep rect: a wide query demonstrating candidate volume.
  if State.sweep_on then
    local sx = 40 + math.floor(usagi.elapsed * 40) % 240
    gfx.rect(sx, 30, 40, 140, gfx.COLOR_BLUE)
    local swept = spatial.query_rect(State.grid, { x = sx, y = 30, w = 40, h = 140 })
    gfx.text("sweep: " .. #swept, sx + 2, 32, gfx.COLOR_WHITE)
  end

  -- Bodies: candidates glow (green = candidate, yellow = refined hit),
  -- everything else is dim.
  for id, m in pairs(State.movers) do
    local is_candidate = false
    for _, cid in ipairs(State.candidates) do
      if cid == id then
        is_candidate = true
        break
      end
    end
    if not is_candidate then
      gfx.rect_fill(m.x, m.y, 6, 6, gfx.COLOR_DARK_BLUE)
    end
  end
  for _, id in ipairs(State.candidates) do
    local m = State.movers[id]
    if m then
      local refined = util.rect_overlap(
        { x = State.mx - 24, y = State.my - 24, w = 48, h = 48 },
        { x = m.x, y = m.y, w = 6, h = 6 }
      )
      gfx.rect_fill(m.x, m.y, 6, 6,
        refined and gfx.COLOR_YELLOW or gfx.COLOR_GREEN)
    end
  end

  gfx.rect(State.mx - 24, State.my - 24, 48, 48, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
