-- runtime/tile.lua (v1.0) — boolean-solidity tile grid for collision,
-- sight, and queries.
--
-- Global `tile`, no `require` needed. NOT auto-ticked: pull-based, like
-- spatial — a map costs nothing per frame unless you call into it. It
-- renders nothing: draw your own debug view (the tile_collision example
-- is one loop of gfx.rect_fill, not a renderer).
--
--   local m = tile.new(8, 8, 40, 30)     -- tile size px, grid cols x rows
--   tile.set_solid(m, 3, 2)              -- default true; false to carve
--   tile.set_row(m, 0, { false, false, true, ... })
--   tile.from_grid(m, grid)              -- flat row-major, cols*rows long
--   tile.is_solid(m, tx, ty)             -- tile coords; OOB = solid
--   tile.solid_at(m, x, y)               -- world px -> tile
--   tile.query_rect(m, { x, y, w, h })   -- dense array of { tx, ty }
--   tile.raycast(m, x0, y0, x1, y1)      -- DDA; first solid { tx, ty } or nil
--
-- Contract (locked, docs/0003 P2.6):
-- - Boolean solidity is v1. Per-tile cost, one-way platforms, and
--   tile metadata are recorded follow-ups, not silent extensions.
-- - Out of bounds reads as SOLID — walls at the edges by default, so a
--   movement bug shows up as "blocked at the map rim" instead of a fall
--   into the void. A map with a deliberate open rim sets its border
--   tiles false explicitly.
-- - Half-open tiles: tile (tx, ty) owns [tx*tw, (tx+1)*tw) x
--   [ty*th, (ty+1)*th). A point exactly on a gridline belongs to the
--   tile on its positive side, and query_rect/raycast agree with
--   solid_at on that rule.
-- - raycast is Amanatides & Woo DDA. A start inside a solid tile (an
--   out-of-bounds tile included) returns that tile immediately; an exact
--   corner crossing checks both adjacent tiles (x-side first), so a
--   diagonal squeeze between two solid corners reads as blocked.
-- - No coupling to SPRITE_SIZE: tile size is whatever the map says
--   (Tiled maps are arbitrary-size).
-- - Maps are plain data (numbers + one flat boolean array, no
--   closures): keep them in game state — they survive live reload and
--   dump/save cleanly.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local tile = {}

local function err(fn_name, arg, expected, got)
  error(
    string.format("tile.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
    3
  )
end

local function check_num(fn_name, arg, v)
  if type(v) ~= "number" then
    err(fn_name, arg, "a number", type(v))
  end
  if v ~= v or v == math.huge or v == -math.huge then
    err(fn_name, arg, "a finite number", tostring(v))
  end
end

local function check_int(fn_name, arg, v)
  check_num(fn_name, arg, v)
  if v % 1 ~= 0 then
    err(fn_name, arg, "an integer", tostring(v))
  end
end

local function check_rect(fn_name, arg_idx, rect)
  if type(rect) ~= "table" then
    err(fn_name, arg_idx, "a rect table {x, y, w, h}", type(rect))
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do
    if type(rect[f]) ~= "number" then
      err(fn_name, arg_idx, "a rect table with numeric '" .. f .. "'", type(rect[f]))
    end
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do
    check_num(fn_name, arg_idx, rect[f])
  end
end

-- Shape check shared by every call: the map table from tile.new. Keys,
-- not cleverness — a plain table of numbers and one flat array.
local function check_map(fn_name, arg_idx, m)
  if
    type(m) ~= "table"
    or type(m.solid) ~= "table"
    or type(m.tile_w) ~= "number"
    or type(m.tile_h) ~= "number"
    or type(m.cols) ~= "number"
    or type(m.rows) ~= "number"
  then
    err(fn_name, arg_idx, "a map (tile.new)", type(m))
  end
end

local function check_tile_x(fn_name, arg_idx, m, tx)
  check_int(fn_name, arg_idx, tx)
  if tx < 0 or tx >= m.cols then
    error(
      string.format(
        "tile.%s: tx %s outside 0..%d (cols - 1)",
        fn_name, tostring(tx), m.cols - 1
      ),
      3
    )
  end
end

local function check_tile_y(fn_name, arg_idx, m, ty)
  check_int(fn_name, arg_idx, ty)
  if ty < 0 or ty >= m.rows then
    error(
      string.format(
        "tile.%s: ty %s outside 0..%d (rows - 1)",
        fn_name, tostring(ty), m.rows - 1
      ),
      3
    )
  end
end

---Creates a map: `tile_w` x `tile_h` px tiles, `cols` x `rows` tiles,
---every tile open. Maps are plain data you own — recreate per scene.
---@param tile_w number  tile width in pixels (> 0)
---@param tile_h number  tile height in pixels (> 0)
---@param cols number  grid columns (> 0, integer)
---@param rows number  grid rows (> 0, integer)
---@return table m
function tile.new(tile_w, tile_h, cols, rows)
  check_num("new", 1, tile_w)
  check_num("new", 2, tile_h)
  check_int("new", 3, cols)
  check_int("new", 4, rows)
  if tile_w <= 0 or tile_h <= 0 or cols <= 0 or rows <= 0 then
    error("tile.new: tile size, cols and rows must be > 0", 3)
  end
  local m = {
    tile_w = tile_w,
    tile_h = tile_h,
    cols = cols,
    rows = rows,
    -- Solidity v1: flat dense array of booleans, row-major, length
    -- cols*rows; index = ty * cols + tx + 1.
    solid = {},
  }
  for i = 1, cols * rows do
    m.solid[i] = false
  end
  return m
end

---Sets one tile's solidity (default true).
---@param m table  from tile.new
---@param tx number  tile column (0-based, integer)
---@param ty number  tile row (0-based, integer)
---@param solid boolean|nil  default true
function tile.set_solid(m, tx, ty, solid)
  check_map("set_solid", 1, m)
  check_tile_x("set_solid", 2, m, tx)
  check_tile_y("set_solid", 3, m, ty)
  if solid == nil then
    solid = true
  end
  if type(solid) ~= "boolean" then
    err("set_solid", 4, "a boolean or nil", type(solid))
  end
  m.solid[ty * m.cols + tx + 1] = solid
end

---Sets one whole row from a dense array of `cols` booleans.
---@param m table  from tile.new
---@param ty number  tile row (0-based, integer)
---@param solids table  dense array of booleans, length cols
function tile.set_row(m, ty, solids)
  check_map("set_row", 1, m)
  check_tile_y("set_row", 2, m, ty)
  if type(solids) ~= "table" then
    err("set_row", 3, "a table", type(solids))
  end
  if #solids ~= m.cols then
    error(
      "tile.set_row: row must have cols (" .. m.cols .. ") entries, got " .. #solids,
      3
    )
  end
  for tx = 1, m.cols do
    local v = solids[tx]
    if type(v) ~= "boolean" then
      err("set_row", 3, "a dense array of booleans", "non-boolean at index " .. tx)
    end
    m.solid[ty * m.cols + tx] = v
  end
end

---Bulk-fills from a flat array, row-major: `grid[(ty * cols + tx) + 1]`
---is tile (tx, ty), length must be cols*rows. (One shape, on purpose —
---array-of-arrays is what the row loop above is for.)
---@param m table  from tile.new
---@param grid table  flat row-major array of booleans, length cols*rows
function tile.from_grid(m, grid)
  check_map("from_grid", 1, m)
  if type(grid) ~= "table" then
    err("from_grid", 2, "a table", type(grid))
  end
  local want = m.cols * m.rows
  if #grid ~= want then
    error(
      "tile.from_grid: grid must be cols*rows (" .. want .. ") entries, got " .. #grid,
      3
    )
  end
  -- Copy, not alias: the map owns its solidity array (a game may reuse
  -- the grid table for something else next frame).
  for i = 1, want do
    local v = grid[i]
    if type(v) ~= "boolean" then
      err("from_grid", 2, "a flat array of booleans", "non-boolean at index " .. i)
    end
    m.solid[i] = v
  end
end

---Reads one tile's solidity. Out of bounds reads as SOLID — walls at
---the edges by default (see the header contract).
---@param m table  from tile.new
---@param tx number  tile column (0-based, integer)
---@param ty number  tile row (0-based, integer)
---@return boolean
function tile.is_solid(m, tx, ty)
  check_map("is_solid", 1, m)
  check_int("is_solid", 2, tx)
  check_int("is_solid", 3, ty)
  if tx < 0 or tx >= m.cols or ty < 0 or ty >= m.rows then
    return true
  end
  return m.solid[ty * m.cols + tx + 1] == true
end

---World-pixel read: converts (x, y) to its tile via the half-open rule
---and answers `is_solid`. Negative coordinates floor correctly.
---@param m table  from tile.new
---@param x number  world x in pixels
---@param y number  world y in pixels
---@return boolean
function tile.solid_at(m, x, y)
  check_map("solid_at", 1, m)
  check_num("solid_at", 2, x)
  check_num("solid_at", 3, y)
  return tile.is_solid(m, math.floor(x / m.tile_w), math.floor(y / m.tile_h))
end

---Tiles overlapped by `rect` ({x, y, w, h}, top-left + size). Returns a
---dense array of `{ tx = .., ty = .. }` with no duplicates — the range
---walk visits each tile once. A rect overhanging the map edge reports
---the outside tiles it overlaps (they read as solid).
---@param m table  from tile.new
---@param rect table  `{ x, y, w, h }`
---@return table tiles
function tile.query_rect(m, rect)
  check_map("query_rect", 1, m)
  check_rect("query_rect", 2, rect)
  if rect.w <= 0 or rect.h <= 0 then
    error("tile.query_rect: w and h must be > 0", 3)
  end
  -- Half-open [x, x + w): a rect ending exactly on a gridline does not
  -- touch the tile beyond it.
  local tx0 = math.floor(rect.x / m.tile_w)
  local ty0 = math.floor(rect.y / m.tile_h)
  local tx1 = math.ceil((rect.x + rect.w) / m.tile_w) - 1
  local ty1 = math.ceil((rect.y + rect.h) / m.tile_h) - 1
  local out, n = {}, 0
  for ty = ty0, ty1 do
    for tx = tx0, tx1 do
      if tile.is_solid(m, tx, ty) then
        n = n + 1
        out[n] = { tx = tx, ty = ty }
      end
    end
  end
  return out
end

---Amanatides & Woo DDA traversal from (x0, y0) to (x1, y1), world px.
---Returns the first solid tile entered as `{ tx = .., ty = .. }`, or nil
---when the ray reaches its end in the open. A start inside a solid tile
---returns that tile immediately; an exact corner crossing checks both
---adjacent tiles (x-side first).
---@param m table  from tile.new
---@param x0 number
---@param y0 number
---@param x1 number
---@param y1 number
---@return table|nil hit
function tile.raycast(m, x0, y0, x1, y1)
  check_map("raycast", 1, m)
  check_num("raycast", 2, x0)
  check_num("raycast", 3, y0)
  check_num("raycast", 4, x1)
  check_num("raycast", 5, y1)
  local tw, th = m.tile_w, m.tile_h
  local tx = math.floor(x0 / tw)
  local ty = math.floor(y0 / th)
  -- Spawning inside a wall hits immediately — the caller's escape hatch.
  if tile.is_solid(m, tx, ty) then
    return { tx = tx, ty = ty }
  end
  local tx1 = math.floor(x1 / tw)
  local ty1 = math.floor(y1 / th)
  if tx == tx1 and ty == ty1 then
    return nil
  end
  local dx, dy = x1 - x0, y1 - y0
  local stepx, stepy = 0, 0
  local tdx, tdy = math.huge, math.huge
  local tmx, tmy = math.huge, math.huge
  -- tdx: ray length that crosses one tile column; tmx: length to the
  -- first vertical gridline. Deltas are 0 iff the ray never crosses
  -- that axis's gridlines (tmx stays huge, that axis never steps).
  if dx > 0 then
    stepx, tdx = 1, tw / dx
    tmx = ((tx + 1) * tw - x0) / dx
  elseif dx < 0 then
    stepx, tdx = -1, -tw / dx
    tmx = (tx * tw - x0) / dx
  end
  if dy > 0 then
    stepy, tdy = 1, th / dy
    tmy = ((ty + 1) * th - y0) / dy
  elseif dy < 0 then
    stepy, tdy = -1, -th / dy
    tmy = (ty * th - y0) / dy
  end
  -- One step per tile crossing; the +2 absorbs float dust at exact
  -- corners. Hitting the guard returns no-hit rather than wedging a
  -- frame (it cannot trigger in exact arithmetic).
  local steps = math.abs(tx1 - tx) + math.abs(ty1 - ty) + 2
  for _ = 1, steps do
    -- Tie at an exact corner goes to x first, so both tiles beside the
    -- corner get checked on consecutive steps.
    if tmx <= tmy then
      tx = tx + stepx
      tmx = tmx + tdx
    else
      ty = ty + stepy
      tmy = tmy + tdy
    end
    if tile.is_solid(m, tx, ty) then
      return { tx = tx, ty = ty }
    end
    if tx == tx1 and ty == ty1 then
      return nil
    end
  end
  return nil
end

-- Pull-based: no tick registration. The seam stays timer -> tween -> anim
-- (physics/nav register their own tickers when they land).

return tile
