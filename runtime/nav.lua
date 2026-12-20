-- nav — A* pathfinding over a small cost grid.
--
-- Global `nav`, no `require` needed. NOT auto-ticked: pathing is pull-
-- based, like `spatial`. Call `nav.path` when an actor needs a route —
-- per decision tick is affordable (pixel-art grids are small; the
-- recorded v1 decision is static costs + re-path, not a dynamic-cost
-- update surface). Nothing here draws or owns engine state.
--
--   local g = nav.grid(20, 15)              -- cols x rows, all costs 1
--   nav.set_cost(g, 5, 3, math.huge)        -- wall
--   nav.set_cost(g, 6, 3, 3.0)              -- mud: walkable, expensive
--   nav.cost(g, 5, 3)                       -- read-back; OOB = math.huge
--   local path = nav.path(g, { x = 1, y = 1 }, { x = 10, y = 8 })
--   for i, tile in ipairs(path) do ... end  -- start -> goal inclusive
--
-- Tile coords are 1-based `{ x = col, y = row }`; fractional values floor.
-- Costs: 1 is the default, any finite number > 0 is legal, math.huge
-- blocks. Costs below 1 are accepted but unsupported by the heuristic —
-- see the contract note below.
--
-- Contract (locked, docs/0003 P2.7):
-- - Static costs v1 (recorded decision: re-pathing per decision tick is
--   affordable; no dynamic-cost update API).
-- - A* over a binary-heap open set. Entering a tile costs 1 straight /
--   sqrt(2) diagonal, times the tile's cost. Heuristic: octile distance,
--   admissible for costs >= 1 — keep costs >= 1 or paths are merely
--   near-optimal.
-- - 8-dir by default; `opts.diagonal = false` for 4-dir. A diagonal move
--   is allowed only when BOTH orthogonal neighbors are open unless
--   `opts.reject_diagonal_corners = false` (no corner cutting by default).
-- - Returns the DENSE ARRAY of `{ x, y }` tiles from start to goal
--   inclusive, or nil when unreachable (walled off, or a blocked or
--   out-of-bounds endpoint). `nav.path(g, p, p)` short-circuits to the
--   one-tile path — you are already there, nothing to traverse.
-- - `opts.limit` (default 2000) caps node expansions; exceeding it ERRORS
--   naming the limit — a bad call must not stall a frame.
-- - Path smoothing is left to games (string-pull / LOS over the tiles).
-- - Scratch A* state (heap, scores) lives on the grid (`g._scratch`) and
--   resets per call via generation stamps: repeated path calls reuse the
--   same arrays instead of growing them.
--
-- Reload behavior: grids are plain data — keep them in game state and
-- they survive live reload; F5 resets nothing you own.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local nav = {}

local SQRT2 = math.sqrt(2)

local function err(fn_name, arg, expected, got)
  error(
    string.format("nav.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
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

local function check_grid(fn_name, arg_idx, g)
  if type(g) ~= "table" or type(g.costs) ~= "table" or type(g.cols) ~= "number" then
    err(fn_name, arg_idx, "a grid (nav.grid)", type(g))
  end
end

-- 1-based (tx, ty) -> dense costs slot. Callers bounds-check first.
local function tile_index(g, tx, ty)
  return tx + (ty - 1) * g.cols
end

local function tile_cost(g, tx, ty)
  if tx < 1 or tx > g.cols or ty < 1 or ty > g.rows then
    return math.huge -- out of bounds is blocked (the read-back rule)
  end
  return g.costs[tile_index(g, tx, ty)]
end

---Creates a `cols` x `rows` cost grid, every tile at cost 1. Plain data:
---keep it in game state, recreate per map.
---@param cols number  grid width in tiles (>= 1; fractional values floor)
---@param rows number  grid height in tiles (>= 1; fractional values floor)
---@return table grid
function nav.grid(cols, rows)
  check_num("grid", 1, cols)
  check_num("grid", 2, rows)
  cols = math.floor(cols)
  rows = math.floor(rows)
  if cols < 1 or rows < 1 then
    error("nav.grid: cols and rows must be >= 1, got " .. cols .. " x " .. rows, 3)
  end
  local costs = {}
  for i = 1, cols * rows do
    costs[i] = 1.0
  end
  return { cols = cols, rows = rows, costs = costs, _scratch = nil }
end

---Sets the cost of one tile. `math.huge` blocks it; finite costs must be
---> 0. Errors when the tile is out of bounds.
---@param grid table  from nav.grid
---@param tx number  tile column (1-based; fractional values floor)
---@param ty number  tile row (1-based; fractional values floor)
---@param cost number  finite > 0, or math.huge
function nav.set_cost(g, tx, ty, cost)
  check_grid("set_cost", 1, g)
  check_num("set_cost", 2, tx)
  check_num("set_cost", 3, ty)
  if type(cost) ~= "number" or cost ~= cost then
    err("set_cost", 4, "a finite number > 0 or math.huge", type(cost))
  end
  if cost ~= math.huge and cost <= 0 then
    error(
      "nav.set_cost: arg 4 must be a finite number > 0 or math.huge, got " .. tostring(cost),
      3
    )
  end
  tx = math.floor(tx)
  ty = math.floor(ty)
  if tx < 1 or tx > g.cols or ty < 1 or ty > g.rows then
    error(
      "nav.set_cost: tile ("
        .. tx .. ", " .. ty .. ") is outside the "
        .. g.cols .. " x " .. g.rows .. " grid",
      3
    )
  end
  g.costs[tile_index(g, tx, ty)] = cost
end

---Reads one tile's cost back. Out of bounds = math.huge (blocked).
---@param grid table
---@param tx number
---@param ty number
---@return number cost
function nav.cost(g, tx, ty)
  check_grid("cost", 1, g)
  check_num("cost", 2, tx)
  check_num("cost", 3, ty)
  return tile_cost(g, math.floor(tx), math.floor(ty))
end

-- Binary min-heap of tile indexes keyed by f. Parallel arrays on the
-- grid's scratch; hn resets per call so the arrays are reused, not grown
-- unboundedly across calls.
local function heap_push(s, idx, f)
  local k = s.hn + 1
  s.hn = k
  s.h_idx[k] = idx
  s.h_f[k] = f
  while k > 1 do
    local p = math.floor(k / 2)
    if s.h_f[p] <= f then
      break
    end
    s.h_idx[k] = s.h_idx[p]
    s.h_f[k] = s.h_f[p]
    s.h_idx[p] = idx
    s.h_f[p] = f
    k = p
  end
end

local function heap_pop(s)
  local top_i = s.h_idx[1]
  local top_f = s.h_f[1]
  local last = s.hn
  s.hn = last - 1
  if last > 1 then
    local li = s.h_idx[last]
    local lf = s.h_f[last]
    s.h_idx[1] = li
    s.h_f[1] = lf
    local k = 1
    while k * 2 <= s.hn do
      local c = k * 2
      if c + 1 <= s.hn and s.h_f[c + 1] < s.h_f[c] then
        c = c + 1
      end
      if s.h_f[c] >= lf then
        break
      end
      s.h_idx[k] = s.h_idx[c]
      s.h_f[k] = s.h_f[c]
      s.h_idx[c] = li
      s.h_f[c] = lf
      k = c
    end
  end
  return top_i, top_f
end

-- Octile distance: max + (sqrt(2) - 1) * min. Admissible for 8-dir moves
-- and for 4-dir (it underestimates manhattan there). dx, dy are >= 0.
local function octile(dx, dy)
  if dx < dy then
    dx, dy = dy, dx
  end
  return dx + (SQRT2 - 1) * dy
end

-- Scratch A* state, allocated once per grid and reused per call. gen
-- stamps replace per-call array wipes: one increment retires every entry.
local function scratch_of(g)
  local s = g._scratch
  if not s or s.size ~= g.cols * g.rows then
    s = {
      size = g.cols * g.rows,
      gen = 0,
      hn = 0,
      h_idx = {},
      h_f = {},
      g_gen = {},
      g_val = {},
      f_val = {},
      came = {},
      closed = {},
    }
    g._scratch = s
  end
  return s
end

-- Flat neighbor deltas: 4-dir first (indices 1..4), diagonals after
-- (5..8). Fixed order keeps results reproducible.
local DX = { -1, 1, 0, 0, -1, 1, -1, 1 }
local DY = { 0, 0, -1, 1, -1, -1, 1, 1 }
local STEP = { 1, 1, 1, 1, SQRT2, SQRT2, SQRT2, SQRT2 }

---A* path from `from` to `to` (both `{ x, y }` tile coords). Options:
---`diagonal` (default true, 8-dir; false = 4-dir), `reject_diagonal_corners`
---(default true: a diagonal move needs BOTH orthogonal neighbors open),
---`limit` (default 2000 — max node expansions; exceeding it ERRORS naming
---the limit so a bad call cannot stall a frame). Entering a tile costs 1
---straight / sqrt(2) diagonal times the tile cost. Returns the dense
---array of `{ x, y }` tiles start -> goal inclusive, or nil when
---unreachable (walled off, or a blocked / out-of-bounds endpoint).
---@param grid table  from nav.grid
---@param from table  `{ x, y }` tile coords
---@param to table  `{ x, y }` tile coords
---@param opts table|nil  `{ diagonal?, reject_diagonal_corners?, limit? }`
---@return table|nil path
function nav.path(g, from, to, opts)
  check_grid("path", 1, g)
  if type(from) ~= "table" then
    err("path", 2, "a point table {x, y}", type(from))
  end
  if type(from.x) ~= "number" or type(from.y) ~= "number" then
    err("path", 2, "a point table with numeric 'x' and 'y'",
      type(from.x) ~= "number" and type(from.x) or type(from.y))
  end
  if type(to) ~= "table" then
    err("path", 3, "a point table {x, y}", type(to))
  end
  if type(to.x) ~= "number" or type(to.y) ~= "number" then
    err("path", 3, "a point table with numeric 'x' and 'y'",
      type(to.x) ~= "number" and type(to.x) or type(to.y))
  end
  local diagonal = true
  local guard = true
  local limit = 2000
  if opts ~= nil then
    if type(opts) ~= "table" then
      err("path", 4, "a table or nil", type(opts))
    end
    if opts.diagonal ~= nil then
      if type(opts.diagonal) ~= "boolean" then
        err("path", "opts.diagonal", "a boolean or nil", type(opts.diagonal))
      end
      diagonal = opts.diagonal
    end
    if opts.reject_diagonal_corners ~= nil then
      if type(opts.reject_diagonal_corners) ~= "boolean" then
        err("path", "opts.reject_diagonal_corners", "a boolean or nil",
          type(opts.reject_diagonal_corners))
      end
      guard = opts.reject_diagonal_corners
    end
    if opts.limit ~= nil then
      check_num("path", "opts.limit", opts.limit)
      if opts.limit < 1 then
        error("nav.path: opts.limit must be >= 1, got " .. tostring(opts.limit), 3)
      end
      limit = math.floor(opts.limit)
    end
  end

  local sx = math.floor(from.x)
  local sy = math.floor(from.y)
  local gx = math.floor(to.x)
  local gy = math.floor(to.y)

  -- Already there: the one-tile path, no walkability check (nothing to
  -- traverse, so the tile's cost cannot matter).
  if sx == gx and sy == gy then
    return { { x = sx, y = sy } }
  end

  -- Blocked endpoints (walls, or out of bounds) have no route by rule.
  if tile_cost(g, sx, sy) == math.huge or tile_cost(g, gx, gy) == math.huge then
    return nil
  end

  local s = scratch_of(g)
  s.gen = s.gen + 1
  local gen = s.gen
  s.hn = 0

  local start_i = tile_index(g, sx, sy)
  local goal_i = tile_index(g, gx, gy)
  s.g_gen[start_i] = gen
  s.g_val[start_i] = 0
  s.f_val[start_i] = octile(math.abs(gx - sx), math.abs(gy - sy))
  s.came[start_i] = 0
  heap_push(s, start_i, s.f_val[start_i])

  local deltas = diagonal and 8 or 4
  local expansions = 0

  while s.hn > 0 do
    local idx_n, f = heap_pop(s)
    -- Lazy deletion: when a better entry was pushed for this tile, the
    -- stale one compares greater than its best f; skip it.
    if f <= s.f_val[idx_n] and s.closed[idx_n] ~= gen then
      s.closed[idx_n] = gen
      expansions = expansions + 1
      if expansions > limit then
        error(
          "nav.path: expansion budget exhausted (opts.limit = "
            .. limit
            .. " expansions; raise opts.limit or shrink the search)",
          3
        )
      end
      if idx_n == goal_i then
        -- Reconstruct the came-chain, then reverse into the dense array.
        local path = {}
        local n = 0
        local cur = goal_i
        while cur ~= 0 do
          local ty = math.floor((cur - 1) / g.cols) + 1
          local tx = cur - (ty - 1) * g.cols
          n = n + 1
          path[n] = { x = tx, y = ty }
          cur = s.came[cur]
        end
        for i = 1, math.floor(n / 2) do
          local j = n + 1 - i
          path[i], path[j] = path[j], path[i]
        end
        return path
      end
      local ty_n = math.floor((idx_n - 1) / g.cols) + 1
      local tx_n = idx_n - (ty_n - 1) * g.cols
      local g_here = s.g_val[idx_n]
      for d = 1, deltas do
        local nx = tx_n + DX[d]
        local ny = ty_n + DY[d]
        if nx >= 1 and nx <= g.cols and ny >= 1 and ny <= g.rows then
          local ni = nx + (ny - 1) * g.cols
          local c = g.costs[ni]
          if c ~= math.huge and s.closed[ni] ~= gen then
            -- Corner-cut guard: a diagonal needs both orthogonal
            -- neighbors open (both are in-bounds whenever the target is).
            if d <= 4
              or not guard
              or (tile_cost(g, tx_n, ny) ~= math.huge and tile_cost(g, nx, ty_n) ~= math.huge)
            then
              local ng = g_here + STEP[d] * c
              if s.g_gen[ni] ~= gen or ng < s.g_val[ni] then
                s.g_gen[ni] = gen
                s.g_val[ni] = ng
                s.came[ni] = idx_n
                local nf = ng + octile(math.abs(gx - nx), math.abs(gy - ny))
                s.f_val[ni] = nf
                heap_push(s, ni, nf)
              end
            end
          end
        end
      end
    end
  end
  return nil -- open set drained: no route
end

-- Pull-based: no tick registration. The seam stays timer -> tween -> anim
-- (physics registers its own ticker).
return nav
