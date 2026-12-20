-- name = nav demo

-- The `nav` subsystem: A* pathing over a cost grid (pull-based -- nothing
-- ticks until you call nav.path). Two enemies chase the player around
-- walls and across a mud patch; the cost field is drawn as colors
-- (dark gray = wall, brown = mud, blue = free) with each active path as
-- its own dotted trail.
--   Arrows / dpad -> move the player one tile (enemies re-path after you)
--   Mud costs 4: watch the paths bend around it when the way around is
--   cheaper than cutting through.
--
-- Costs are plain numbers on the grid -- edit the MAP strings below and
-- the next path call sees them (static costs v1). Path smoothing is left
-- to games; enemies here walk the raw tile route.

local TILE = 16
local COLS, ROWS = 20, 13
local WALK_SPEED = 38

-- # = wall, 2 = mud (cost 4), everything else = open (cost 1).
local MAP = {
  "####################",
  "#........#.........#",
  "#..##....#....###..#",
  "#..##.........###..#",
  "#.......##.........#",
  "#..2....##....222..#",
  "#..2..........222..#",
  "#........##........#",
  "#...###...#...##...#",
  "#...#......#......##",
  "#...#..##..#..##...#",
  "#..................#",
  "####################",
}

local function tile_center(t)
  return (t - 1) * TILE + TILE / 2
end

function _init()
  State = State or {}
  if not State.g then
    State.g = nav.grid(COLS, ROWS)
    for ty = 1, ROWS do
      for tx = 1, COLS do
        local c = MAP[ty]:sub(tx, tx)
        if c == "#" then
          nav.set_cost(State.g, tx, ty, math.huge)
        elseif c == "2" then
          nav.set_cost(State.g, tx, ty, 4)
        end
      end
    end
    State.player = { tx = 2, ty = 2 }
    State.enemies = {
      { tx = 18, ty = 11, px = tile_center(18), py = tile_center(11),
        path = nil, i = 1, repath = 0, color = gfx.COLOR_PINK },
      { tx = 11, ty = 6, px = tile_center(11), py = tile_center(6),
        path = nil, i = 1, repath = 0.2, color = gfx.COLOR_ORANGE },
    }
  end
end

local function move_toward(e, tx, ty, dt)
  local cx, cy = tile_center(tx), tile_center(ty)
  local dx, dy = cx - e.px, cy - e.py
  local dist = math.sqrt(dx * dx + dy * dy)
  local step = WALK_SPEED * dt
  if dist <= step then
    e.px, e.py = cx, cy
    return true
  end
  e.px = e.px + dx / dist * step
  e.py = e.py + dy / dist * step
  return false
end

function _update(dt)
  local p = State.player
  -- Player steps one tile per press; walls block (out of bounds = huge).
  if input.pressed(input.LEFT) and nav.cost(State.g, p.tx - 1, p.ty) ~= math.huge then
    p.tx = p.tx - 1
  end
  if input.pressed(input.RIGHT) and nav.cost(State.g, p.tx + 1, p.ty) ~= math.huge then
    p.tx = p.tx + 1
  end
  if input.pressed(input.UP) and nav.cost(State.g, p.tx, p.ty - 1) ~= math.huge then
    p.ty = p.ty - 1
  end
  if input.pressed(input.DOWN) and nav.cost(State.g, p.tx, p.ty + 1) ~= math.huge then
    p.ty = p.ty + 1
  end

  -- Enemies re-path to the player tile on a cooldown, then walk the
  -- route tile by tile. nav.path returns nil only when unreachable,
  -- which cannot happen on this connected map -- but guard anyway.
  for _, e in ipairs(State.enemies) do
    e.repath = e.repath - dt
    if e.repath <= 0 or not e.path or e.i > #e.path then
      e.path = nav.path(State.g, { x = e.tx, y = e.ty }, { x = p.tx, y = p.ty })
      e.i = 2 -- skip the start tile
      e.repath = 0.4
    end
    if e.path and e.i <= #e.path then
      local t = e.path[e.i]
      if move_toward(e, t.x, t.y, dt) then
        e.tx, e.ty = t.x, t.y
        e.i = e.i + 1
      end
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  -- Cost-field debug view: one tile, one color.
  for ty = 1, ROWS do
    for tx = 1, COLS do
      local c = nav.cost(State.g, tx, ty)
      local color
      if c == math.huge then
        color = gfx.COLOR_DARK_GRAY
      elseif c > 1 then
        color = gfx.COLOR_BROWN
      else
        color = gfx.COLOR_DARK_BLUE
      end
      gfx.rect_fill((tx - 1) * TILE, (ty - 1) * TILE, TILE, TILE, color)
    end
  end

  -- Active paths as dotted trails (one dot per remaining tile).
  for _, e in ipairs(State.enemies) do
    if e.path then
      for i = e.i, #e.path do
        gfx.circ_fill(tile_center(e.path[i].x), tile_center(e.path[i].y), 2, e.color)
      end
    end
  end

  gfx.rect_fill(tile_center(State.player.tx) - 6, tile_center(State.player.ty) - 6, 12, 12,
    gfx.COLOR_GREEN)
  for _, e in ipairs(State.enemies) do
    gfx.circ_fill(e.px, e.py, 5, e.color)
  end

  gfx.text("arrows: move - enemies path around walls + mud", 4, 214, gfx.COLOR_WHITE)
  gfx.text("path lengths: "
    .. (State.enemies[1].path and (#State.enemies[1].path - State.enemies[1].i) or 0)
    .. " / "
    .. (State.enemies[2].path and (#State.enemies[2].path - State.enemies[2].i) or 0),
    4, 224, gfx.COLOR_LIGHT_GRAY)
end
