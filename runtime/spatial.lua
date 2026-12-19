-- spatial — uniform-grid broad phase for rect/circle bodies.
--
-- Global `spatial`, no `require` needed. NOT auto-ticked: this is a
-- pull-based data structure. Games insert/move bodies every frame (or on
-- spawn) and query candidates; there is no per-frame cost unless you call
-- it. The future `physics` subsystem uses it as its broad phase.
--
--   local grid = spatial.new(32, 32)        -- cell size; recreate per scene
--   spatial.insert(grid, id, x, y, w, h)    -- rect body (top-left + size)
--   spatial.insert_circle(grid, id, x, y, r)
--   spatial.move(grid, id, x, y)            -- keeps the cell bookkeeping
--   spatial.remove(grid, id)
--   local ids = spatial.query_rect(grid, { x = 0, y = 0, w = 64, h = 64 })
--   local ids = spatial.query_circle(grid, { x = 10, y = 10, r = 8 })
--
-- Contract (locked):
-- - `query_*` returns a DENSE ARRAY of candidate ids with no duplicates —
--   a body spanning cells is stored once per overlapped cell, and the
--   query path dedupes by id.
-- - Circle bodies bucket by their bounding square (AABB); candidates are
--   NOT distance-refined — this is broad phase only, refine in the caller.
-- - `id` is any Lua value except nil (entity reference or integer).
-- - `move` costs O(cells touched); out-of-bounds coordinates are legal —
--   cells hash to a signed grid with no fixed world bounds.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local spatial = {}

-- Bodies: id -> { x, y, hw, hh } (center + half-extents) and the set of
-- cell keys it occupies. Cells: key -> { [id] = true }.
local function err(fn_name, arg, expected, got)
  error(
    string.format("spatial.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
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

local function check_rect(fn_name, arg_idx, rect)
  if type(rect) ~= "table" then
    err(fn_name, arg_idx, "a rect table {x, y, w, h}", type(rect))
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do
    if type(rect[f]) ~= "number" then
      err(fn_name, arg_idx, "a rect table with numeric '" .. f .. "'", type(rect[f]))
    end
  end
end

local function check_circ(fn_name, arg_idx, circ)
  if type(circ) ~= "table" then
    err(fn_name, arg_idx, "a circle table {x, y, r}", type(circ))
  end
  for _, f in ipairs({ "x", "y", "r" }) do
    if type(circ[f]) ~= "number" then
      err(fn_name, arg_idx, "a circle table with numeric '" .. f .. "'", type(circ[f]))
    end
  end
end

local function key_of(g, cx, cy)
  -- Signed grid: cell coords can be negative; encode into one string key.
  return cx .. "," .. cy
end

local function cell_range(g, x, y, hw, hh)
  local cx0 = math.floor((x - hw) / g.cell_w)
  local cy0 = math.floor((y - hh) / g.cell_h)
  local cx1 = math.floor((x + hw) / g.cell_w)
  local cy1 = math.floor((y + hh) / g.cell_h)
  return cx0, cy0, cx1, cy1
end

local function place(g, id, x, y, hw, hh)
  local body = g.bodies[id]
  -- Unplace the old cells first (move = re-place).
  if body then
    for k in pairs(body.cells) do
      local cell = g.cells[k]
      if cell then
        cell[id] = nil
        if next(cell) == nil then
          g.cells[k] = nil
        end
      end
    end
  end
  local cells = {}
  local cx0, cy0, cx1, cy1 = cell_range(g, x, y, hw, hh)
  for cx = cx0, cx1 do
    for cy = cy0, cy1 do
      local k = key_of(g, cx, cy)
      local cell = g.cells[k]
      if not cell then
        cell = {}
        g.cells[k] = cell
      end
      cell[id] = true
      cells[k] = true
    end
  end
  g.bodies[id] = { x = x, y = y, hw = hw, hh = hh, cells = cells }
end

---Creates a uniform grid with `cell_w` x `cell_h` cells. Recreate per
---scene; grids hold no engine state, so they are plain data you own.
---@param cell_w number  cell width in pixels (> 0)
---@param cell_h number  cell height in pixels (> 0)
---@return table grid
function spatial.new(cell_w, cell_h)
  check_num("new", 1, cell_w)
  check_num("new", 2, cell_h)
  if cell_w <= 0 or cell_h <= 0 then
    error("spatial.new: cell sizes must be > 0, got " .. cell_w .. "x" .. cell_h, 3)
  end
  return { cell_w = cell_w, cell_h = cell_h, bodies = {}, cells = {} }
end

---Inserts (or replaces) a rect body. `id` is any non-nil Lua value.
---@param grid table  from spatial.new
---@param id any  entity reference or integer
---@param x number  top-left x
---@param y number  top-left y
---@param w number  width (> 0)
---@param h number  height (> 0)
function spatial.insert(grid, id, x, y, w, h)
  if type(grid) ~= "table" or type(grid.bodies) ~= "table" then
    err("insert", 1, "a grid (spatial.new)", type(grid))
  end
  if id == nil then
    err("insert", 2, "a non-nil id", "nil")
  end
  check_num("insert", 3, x)
  check_num("insert", 4, y)
  check_num("insert", 5, w)
  check_num("insert", 6, h)
  if w <= 0 or h <= 0 then
    error("spatial.insert: w and h must be > 0", 3)
  end
  -- Store as center + half-extents (top-left + size input).
  place(grid, id, x + w / 2, y + h / 2, w / 2, h / 2)
end

---Inserts (or replaces) a circle body. Circles bucket by their bounding
---square; queries return them unrefined (broad phase only).
---@param grid table
---@param id any
---@param x number  center x
---@param y number  center y
---@param r number  radius (> 0)
function spatial.insert_circle(grid, id, x, y, r)
  if type(grid) ~= "table" or type(grid.bodies) ~= "table" then
    err("insert_circle", 1, "a grid (spatial.new)", type(grid))
  end
  if id == nil then
    err("insert_circle", 2, "a non-nil id", "nil")
  end
  check_num("insert_circle", 3, x)
  check_num("insert_circle", 4, y)
  check_num("insert_circle", 5, r)
  if r <= 0 then
    error("spatial.insert_circle: r must be > 0", 3)
  end
  place(grid, id, x, y, r, r)
end

---Moves a body (keeps the id -> cells bookkeeping). Errors naming the id
---when the body was never inserted.
---@param grid table
---@param id any
---@param x number  new top-left x (rect bodies) or center x (circles)
---@param y number  new top-left y (rect bodies) or center y (circles)
function spatial.move(grid, id, x, y)
  if type(grid) ~= "table" or type(grid.bodies) ~= "table" then
    err("move", 1, "a grid (spatial.new)", type(grid))
  end
  check_num("move", 3, x)
  check_num("move", 4, y)
  local body = grid.bodies[id]
  if not body then
    error("spatial.move: unknown id " .. tostring(id) .. " (insert first)", 3)
  end
  place(grid, id, x, y, body.hw, body.hh)
end

---Removes a body. Nil-safe for unknown ids.
---@param grid table
---@param id any
function spatial.remove(grid, id)
  if type(grid) ~= "table" or type(grid.bodies) ~= "table" then
    err("remove", 1, "a grid (spatial.new)", type(grid))
  end
  local body = grid.bodies[id]
  if not body then
    return
  end
  for k in pairs(body.cells) do
    local cell = grid.cells[k]
    if cell then
      cell[id] = nil
      if next(cell) == nil then
        grid.cells[k] = nil
      end
    end
  end
  grid.bodies[id] = nil
end

---Collects the ids of every body overlapping `rect` ({x, y, w, h},
---top-left + size). Returns a dense array with no duplicates; refine
---actual overlap in the caller.
---@param grid table
---@param rect table  `{ x, y, w, h }`
---@return table ids
function spatial.query_rect(grid, rect)
  if type(grid) ~= "table" or type(grid.cells) ~= "table" then
    err("query_rect", 1, "a grid (spatial.new)", type(grid))
  end
  check_rect("query_rect", 2, rect)
  local hw, hh = rect.w / 2, rect.h / 2
  local cx, cy = rect.x + hw, rect.y + hh
  local cx0, cy0, cx1, cy1 = cell_range(grid, cx, cy, hw, hh)
  local out, n = {}, 0
  local seen = nil
  for cx_i = cx0, cx1 do
    for cy_i = cy0, cy1 do
      local cell = grid.cells[key_of(grid, cx_i, cy_i)]
      if cell then
        for id in pairs(cell) do
          if seen == nil then
            seen = {}
          end
          if not seen[id] then
            seen[id] = true
            n = n + 1
            out[n] = id
          end
        end
      end
    end
  end
  return out
end

---Collects the ids of every body overlapping `circ` ({x, y, r}). Same
---contract as query_rect: broad phase, dense, deduped, unrefined.
---@param grid table
---@param circ table  `{ x, y, r }`
---@return table ids
function spatial.query_circle(grid, circ)
  if type(grid) ~= "table" or type(grid.cells) ~= "table" then
    err("query_circle", 1, "a grid (spatial.new)", type(grid))
  end
  check_circ("query_circle", 2, circ)
  local cx0, cy0, cx1, cy1 =
    cell_range(grid, circ.x, circ.y, circ.r, circ.r)
  local out, n = {}, 0
  local seen = nil
  for cx_i = cx0, cx1 do
    for cy_i = cy0, cy1 do
      local cell = grid.cells[key_of(grid, cx_i, cy_i)]
      if cell then
        for id in pairs(cell) do
          if seen == nil then
            seen = {}
          end
          if not seen[id] then
            seen[id] = true
            n = n + 1
            out[n] = id
          end
        end
      end
    end
  end
  return out
end

---Number of live bodies (debug/testing aid).
---@param grid table
---@return integer count
function spatial.count(grid)
  if type(grid) ~= "table" or type(grid.bodies) ~= "table" then
    err("count", 1, "a grid (spatial.new)", type(grid))
  end
  local n = 0
  for _ in pairs(grid.bodies) do
    n = n + 1
  end
  return n
end

-- Pull-based: no tick registration. The seam stays timer -> tween -> anim
-- (physics registers its own ticker when it lands).

return spatial
