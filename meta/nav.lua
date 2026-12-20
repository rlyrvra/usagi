---@meta
-- meta/nav.lua (v1.0)
-- usagi nav API stubs for lua-language-server.
-- Declarations only; never executed.

---A* pathfinding over a small cost grid. Pull-based (no tick, no
---per-frame cost unless called): call `nav.path` when an actor needs a
---route — per decision tick is affordable. Tile coords are 1-based
---`{ x = col, y = row }` (fractional values floor). Costs default to 1,
---`math.huge` blocks a tile, any finite number > 0 is legal — keep
--->= 1 for provable optimality (the octile heuristic assumes it).
---Grids are plain data: keep them in game state (they survive live
---reload); F5 resets nothing you own.
nav = {}

---Creates a `cols` x `rows` cost grid, every tile at cost 1. Recreate
---per map.
---@param cols number  grid width in tiles (>= 1; fractional values floor)
---@param rows number  grid height in tiles (>= 1; fractional values floor)
---@return table grid
function nav.grid(cols, rows) end

---Sets the cost of one tile. `math.huge` blocks it; finite costs must be
---> 0. Errors when the tile is out of bounds.
---@param grid table  from nav.grid
---@param tx number  tile column (1-based; fractional values floor)
---@param ty number  tile row (1-based; fractional values floor)
---@param cost number  finite > 0, or math.huge
function nav.set_cost(grid, tx, ty, cost) end

---Reads one tile's cost back. Out of bounds = math.huge (blocked).
---@param grid table
---@param tx number
---@param ty number
---@return number cost
function nav.cost(grid, tx, ty) end

---A* path from `from` to `to` (both `{ x, y }` tile coords). Options:
---`diagonal` (default true, 8-dir; false = 4-dir), `reject_diagonal_corners`
---(default true: a diagonal move needs BOTH orthogonal neighbors open —
---no corner cutting), `limit` (default 2000 — max node expansions;
---exceeding it ERRORS naming the limit so a bad call cannot stall a
---frame). Entering a tile costs 1 straight / sqrt(2) diagonal times the
---tile cost. Returns the dense array of `{ x, y }` tiles start -> goal
---inclusive, or nil when unreachable (walled off, or a blocked /
---out-of-bounds endpoint). Path smoothing is left to games.
---@param grid table
---@param from table  `{ x, y }` tile coords
---@param to table  `{ x, y }` tile coords
---@param opts table|nil  `{ diagonal?, reject_diagonal_corners?, limit? }`
---@return table|nil path
function nav.path(grid, from, to, opts) end
