---@meta
-- meta/spatial.lua (v1.0)
-- usagi spatial API stubs for lua-language-server.
-- Declarations only; never executed.

---Uniform-grid broad phase for rect/circle bodies. Pull-based (no
---per-frame cost unless called): insert/move bodies, query candidates,
---refine actual overlap in the caller. `query_*` returns a dense array of
---ids with no duplicates; circles bucket by their bounding square and are
---returned unrefined. Plain data: grids survive live reload as game
---state; F5 resets nothing (you own the grid).
spatial = {}

---Creates a uniform grid with `cell_w` x `cell_h` cells. Recreate per
---scene.
---@param cell_w number  cell width in pixels (> 0)
---@param cell_h number  cell height in pixels (> 0)
---@return table grid
function spatial.new(cell_w, cell_h) end

---Inserts (or replaces) a rect body (top-left + size). `id` is any non-nil
---Lua value.
---@param grid table
---@param id any
---@param x number
---@param y number
---@param w number  width (> 0)
---@param h number  height (> 0)
function spatial.insert(grid, id, x, y, w, h) end

---Inserts (or replaces) a circle body (center + radius, > 0). Circles
---bucket by their bounding square; queries return them unrefined.
---@param grid table
---@param id any
---@param x number  center x
---@param y number  center y
---@param r number  radius (> 0)
function spatial.insert_circle(grid, id, x, y, r) end

---Moves a body, keeping the cell bookkeeping. Errors naming the id when
---the body was never inserted.
---@param grid table
---@param id any
---@param x number  new top-left x (rects) or center x (circles)
---@param y number  new top-left y (rects) or center y (circles)
function spatial.move(grid, id, x, y) end

---Removes a body. Nil-safe for unknown ids.
---@param grid table
---@param id any
function spatial.remove(grid, id) end

---Ids of every body overlapping `rect` (`{ x, y, w, h }`, top-left +
---size). Dense array, no duplicates, broad phase only.
---@param grid table
---@param rect table
---@return table ids
function spatial.query_rect(grid, rect) end

---Ids of every body overlapping `circ` (`{ x, y, r }`). Same contract as
---query_rect.
---@param grid table
---@param circ table
---@return table ids
function spatial.query_circle(grid, circ) end

---Number of live bodies (debug/testing aid).
---@param grid table
---@return integer count
function spatial.count(grid) end
