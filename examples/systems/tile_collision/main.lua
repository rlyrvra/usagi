-- name = tile collision demo

-- The `tile` subsystem: a boolean-solidity grid driving AABB walking and
-- DDA raycasts. tile renders nothing -- the blocky debug view below is
-- this example's own gfx.rect_fill loop, not a tilemap renderer.
--   Arrows / dpad -> walk the box (axis-separated AABB stepping)
--   1 / BTN1 -> reset the box to spawn
--   2 / BTN2 -> move the raycast marker to its next preset
--
-- The map is built with tile.from_grid from one flat row-major array
-- (sketch "# = solid"). Notice two locked behaviors: the sketch rim is
-- OPEN, yet you cannot walk out -- out of bounds reads as solid, walls
-- at the edges by default. And the green/red sight line to the marker
-- is tile.raycast: first solid tile hit, or nil.

local T = 16    -- tile size in px
local COLS = 20
local ROWS = 11
local SPEED = 60

-- Hand-made level: "#" = solid, "." = open. Flattened row-major for
-- tile.from_grid (grid[(ty * cols + tx) + 1] is tile (tx, ty)).
local SKETCH = {
  "....................",
  "....................",
  "....######..........",
  "....#...............",
  "....#...####........",
  "....#...#.......####",
  "........#...........",
  "..####..#...#.......",
  "......###...#.......",
  ".............#......",
  "..............####..",
}

local MARKERS = { { 64, 24 }, { 288, 152 }, { 24, 152 }, { 160, 88 } }

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.map then
    local m = tile.new(T, T, COLS, ROWS)
    local grid = {}
    for i = 1, COLS * ROWS do grid[i] = false end
    for ty = 0, ROWS - 1 do
      local row = SKETCH[ty + 1]
      for tx = 0, COLS - 1 do
        grid[ty * COLS + tx + 1] = row:sub(tx + 1, tx + 1) == "#"
      end
    end
    tile.from_grid(m, grid)
    State.map = m
    State.spawn = { x = 3 * T + 2, y = 5 * T + 2 }
    State.p = { x = State.spawn.x, y = State.spawn.y, w = 10, h = 10 }
    State.marker_i = 1
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 3 then table.remove(State.log) end
  print(text)
end

-- AABB vs solid tiles through its four corners; OOB reads solid, which
-- is what stops the box at the open sketch rim.
local function box_blocked(x, y)
  local m = State.map
  local w, h = State.p.w - 1, State.p.h - 1
  return tile.solid_at(m, x, y)
    or tile.solid_at(m, x + w, y)
    or tile.solid_at(m, x, y + h)
    or tile.solid_at(m, x + w, y + h)
end

function _update(dt)
  local dx, dy = 0, 0
  if input.held(input.LEFT) then dx = dx - SPEED * dt end
  if input.held(input.RIGHT) then dx = dx + SPEED * dt end
  if input.held(input.UP) then dy = dy - SPEED * dt end
  if input.held(input.DOWN) then dy = dy + SPEED * dt end
  local p = State.p
  if dx ~= 0 and not box_blocked(p.x + dx, p.y) then p.x = p.x + dx end
  if dy ~= 0 and not box_blocked(p.x, p.y + dy) then p.y = p.y + dy end

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.p.x = State.spawn.x
    State.p.y = State.spawn.y
    log("reset to spawn")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.marker_i = State.marker_i % #MARKERS + 1
    log("marker " .. State.marker_i .. " of " .. #MARKERS)
  end

  -- Live sight line: player center -> marker. nil = clear, else hit tile.
  local marker = MARKERS[State.marker_i]
  State.ray = tile.raycast(State.map,
    State.p.x + State.p.w / 2, State.p.y + State.p.h / 2,
    marker[1], marker[2])
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("tile subsystem", 4, 4, gfx.COLOR_WHITE)

  -- The debug view: one filled rect per solid tile.
  for ty = 0, ROWS - 1 do
    for tx = 0, COLS - 1 do
      if tile.is_solid(State.map, tx, ty) then
        gfx.rect_fill(tx * T, ty * T, T, T, gfx.COLOR_DARK_GRAY)
      end
    end
  end

  local marker = MARKERS[State.marker_i]
  local cx = State.p.x + State.p.w / 2
  local cy = State.p.y + State.p.h / 2
  if State.ray then
    gfx.line(cx, cy, marker[1], marker[2], gfx.COLOR_RED)
    gfx.rect_fill(State.ray.tx * T + 1, State.ray.ty * T + 1, T - 2, T - 2,
      gfx.COLOR_ORANGE)
    gfx.text("blocked", 4, 22, gfx.COLOR_RED)
  else
    gfx.line(cx, cy, marker[1], marker[2], gfx.COLOR_GREEN)
    gfx.text("clear", 4, 22, gfx.COLOR_GREEN)
  end
  gfx.circ_fill(marker[1], marker[2], 3, gfx.COLOR_PINK)

  -- The walker.
  gfx.rect_fill(State.p.x, State.p.y, State.p.w, State.p.h, gfx.COLOR_WHITE)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 40 + 10 * (i - 1), i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
