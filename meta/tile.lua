---@meta
-- meta/tile.lua (v1.0)
-- usagi tile API stubs for lua-language-server.
-- Declarations only; never executed.

---Boolean-solidity tile grid for collision, sight, and queries.
---Pull-based (no per-frame cost unless called); renders nothing — draw
---your own debug view. Out of bounds reads as SOLID (walls at the edges
---by default); tiles are half-open `[tx*w, (tx+1)*w)` and every query
---agrees on that rule. Maps are plain data (numbers + one flat boolean
---array): keep them in game state; they survive live reload, F5 resets
---nothing (you own the map). Boolean solidity is v1; cost/one-way tiles
---are recorded follow-ups.
tile = {}

---Creates a map: `tile_w` x `tile_h` px tiles, `cols` x `rows` tiles,
---every tile open. Recreate per scene.
---@param tile_w number  tile width in pixels (> 0)
---@param tile_h number  tile height in pixels (> 0)
---@param cols number  grid columns (> 0, integer)
---@param rows number  grid rows (> 0, integer)
---@return table m
function tile.new(tile_w, tile_h, cols, rows) end

---Sets one tile's solidity (default true). Out-of-bounds tile coords
---error naming the bounds.
---@param m table  from tile.new
---@param tx number  tile column (0-based, integer)
---@param ty number  tile row (0-based, integer)
---@param solid boolean|nil  default true
function tile.set_solid(m, tx, ty, solid) end

---Sets one whole row from a dense array of `cols` booleans.
---@param m table  from tile.new
---@param ty number  tile row (0-based, integer)
---@param solids table  dense array of booleans, length cols
function tile.set_row(m, ty, solids) end

---Bulk-fills from a flat row-major array: `grid[(ty * cols + tx) + 1]`
---is tile (tx, ty), length must be cols*rows.
---@param m table  from tile.new
---@param grid table  flat row-major array of booleans, length cols*rows
function tile.from_grid(m, grid) end

---Reads one tile's solidity. Out of bounds reads as SOLID — walls at
---the edges by default.
---@param m table  from tile.new
---@param tx number  tile column (0-based, integer)
---@param ty number  tile row (0-based, integer)
---@return boolean
function tile.is_solid(m, tx, ty) end

---World-pixel read: converts (x, y) to its tile via the half-open rule
---and answers `is_solid`. Negative coordinates floor correctly.
---@param m table  from tile.new
---@param x number  world x in pixels
---@param y number  world y in pixels
---@return boolean
function tile.solid_at(m, x, y) end

---Tiles overlapped by `rect` ({x, y, w, h}, top-left + size). Dense
---array of `{ tx = .., ty = .. }`, no duplicates; a rect overhanging
---the map edge reports the outside tiles it overlaps (they read as
---solid).
---@param m table  from tile.new
---@param rect table  `{ x, y, w, h }`
---@return table tiles
function tile.query_rect(m, rect) end

---Amanatides & Woo DDA traversal from (x0, y0) to (x1, y1), world px.
---First solid tile entered as `{ tx = .., ty = .. }`, or nil when the
---ray reaches its end in the open. A start inside a solid tile returns
---that tile immediately; an exact corner crossing checks both adjacent
---tiles (x-side first).
---@param m table  from tile.new
---@param x0 number
---@param y0 number
---@param x1 number
---@param y1 number
---@return table|nil hit
function tile.raycast(m, x0, y0, x1, y1) end
