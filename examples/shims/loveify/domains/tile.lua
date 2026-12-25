-- === tile (ported) ===

-- tile module (PORTED) -----------------------------------------------------
-- Boolean-solidity tile grid with DDA raycasts, ported verbatim from
-- runtime/tile.lua: it is pure Lua with no engine dependency, so Love2D
-- games get the real thing, not a stub. Contract highlights: out of
-- bounds reads as SOLID (walls at the edges by default); tiles are
-- half-open and every query agrees on the rule; renders nothing.

tile = {}
function tile_err(fn_name, arg, expected, got)
  error(string.format("tile.%s: arg %s must be %s, got %s", fn_name,
    tostring(arg), expected, got), 3)
end
function tile_num(fn_name, arg, v)
  if type(v) ~= "number" then tile_err(fn_name, arg, "a number", type(v)) end
  if v ~= v or v == math.huge or v == -math.huge then
    tile_err(fn_name, arg, "a finite number", tostring(v))
  end
end
function tile_int(fn_name, arg, v)
  tile_num(fn_name, arg, v)
  if v % 1 ~= 0 then tile_err(fn_name, arg, "an integer", tostring(v)) end
end
function tile_rect(fn_name, arg_idx, rect)
  if type(rect) ~= "table" then
    tile_err(fn_name, arg_idx, "a rect table {x, y, w, h}", type(rect))
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do
    if type(rect[f]) ~= "number" then
      tile_err(fn_name, arg_idx, "a rect table with numeric '" .. f .. "'",
        type(rect[f]))
    end
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do tile_num(fn_name, arg_idx, rect[f]) end
end
function tile_map(fn_name, arg_idx, m)
  if
    type(m) ~= "table"
    or type(m.solid) ~= "table"
    or type(m.tile_w) ~= "number"
    or type(m.tile_h) ~= "number"
    or type(m.cols) ~= "number"
    or type(m.rows) ~= "number"
  then
    tile_err(fn_name, arg_idx, "a map (tile.new)", type(m))
  end
end
function tile_tx(fn_name, arg_idx, m, tx)
  tile_int(fn_name, arg_idx, tx)
  if tx < 0 or tx >= m.cols then
    error(string.format("tile.%s: tx %s outside 0..%d (cols - 1)",
      fn_name, tostring(tx), m.cols - 1), 3)
  end
end
function tile_ty(fn_name, arg_idx, m, ty)
  tile_int(fn_name, arg_idx, ty)
  if ty < 0 or ty >= m.rows then
    error(string.format("tile.%s: ty %s outside 0..%d (rows - 1)",
      fn_name, tostring(ty), m.rows - 1), 3)
  end
end

function tile.new(tile_w, tile_h, cols, rows)
  tile_num("new", 1, tile_w)
  tile_num("new", 2, tile_h)
  tile_int("new", 3, cols)
  tile_int("new", 4, rows)
  if tile_w <= 0 or tile_h <= 0 or cols <= 0 or rows <= 0 then
    error("tile.new: tile size, cols and rows must be > 0", 3)
  end
  local m = { tile_w = tile_w, tile_h = tile_h, cols = cols, rows = rows,
              solid = {} }
  for i = 1, cols * rows do m.solid[i] = false end
  return m
end

function tile.set_solid(m, tx, ty, solid)
  tile_map("set_solid", 1, m)
  tile_tx("set_solid", 2, m, tx)
  tile_ty("set_solid", 3, m, ty)
  if solid == nil then solid = true end
  if type(solid) ~= "boolean" then
    tile_err("set_solid", 4, "a boolean or nil", type(solid))
  end
  m.solid[ty * m.cols + tx + 1] = solid
end

function tile.set_row(m, ty, solids)
  tile_map("set_row", 1, m)
  tile_ty("set_row", 2, m, ty)
  if type(solids) ~= "table" then tile_err("set_row", 3, "a table", type(solids)) end
  if #solids ~= m.cols then
    error("tile.set_row: row must have cols (" .. m.cols .. ") entries, got " ..
      #solids, 3)
  end
  for tx = 1, m.cols do
    local v = solids[tx]
    if type(v) ~= "boolean" then
      tile_err("set_row", 3, "a dense array of booleans",
        "non-boolean at index " .. tx)
    end
    m.solid[ty * m.cols + tx] = v
  end
end

function tile.from_grid(m, grid)
  tile_map("from_grid", 1, m)
  if type(grid) ~= "table" then tile_err("from_grid", 2, "a table", type(grid)) end
  local want = m.cols * m.rows
  if #grid ~= want then
    error("tile.from_grid: grid must be cols*rows (" .. want ..
      ") entries, got " .. #grid, 3)
  end
  for i = 1, want do
    local v = grid[i]
    if type(v) ~= "boolean" then
      tile_err("from_grid", 2, "a flat array of booleans",
        "non-boolean at index " .. i)
    end
    m.solid[i] = v
  end
end

function tile.is_solid(m, tx, ty)
  tile_map("is_solid", 1, m)
  tile_int("is_solid", 2, tx)
  tile_int("is_solid", 3, ty)
  if tx < 0 or tx >= m.cols or ty < 0 or ty >= m.rows then return true end
  return m.solid[ty * m.cols + tx + 1] == true
end

function tile.solid_at(m, x, y)
  tile_map("solid_at", 1, m)
  tile_num("solid_at", 2, x)
  tile_num("solid_at", 3, y)
  return tile.is_solid(m, math.floor(x / m.tile_w), math.floor(y / m.tile_h))
end

function tile.query_rect(m, rect)
  tile_map("query_rect", 1, m)
  tile_rect("query_rect", 2, rect)
  if rect.w <= 0 or rect.h <= 0 then
    error("tile.query_rect: w and h must be > 0", 3)
  end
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

function tile.raycast(m, x0, y0, x1, y1)
  tile_map("raycast", 1, m)
  tile_num("raycast", 2, x0)
  tile_num("raycast", 3, y0)
  tile_num("raycast", 4, x1)
  tile_num("raycast", 5, y1)
  local tw, th = m.tile_w, m.tile_h
  local tx, ty = math.floor(x0 / tw), math.floor(y0 / th)
  if tile.is_solid(m, tx, ty) then return { tx = tx, ty = ty } end
  local tx1, ty1 = math.floor(x1 / tw), math.floor(y1 / th)
  if tx == tx1 and ty == ty1 then return nil end
  local dx, dy = x1 - x0, y1 - y0
  local stepx, stepy, tdx, tdy, tmx, tmy = 0, 0, math.huge, math.huge,
                                          math.huge, math.huge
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
  local steps = math.abs(tx1 - tx) + math.abs(ty1 - ty) + 2
  for _ = 1, steps do
    if tmx <= tmy then
      tx = tx + stepx
      tmx = tmx + tdx
    else
      ty = ty + stepy
      tmy = tmy + tdy
    end
    if tile.is_solid(m, tx, ty) then return { tx = tx, ty = ty } end
    if tx == tx1 and ty == ty1 then return nil end
  end
  return nil
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "tile",
  install = function(S)
    S.tile = tile
    S.__domains.tile = tile
  end,
}
