-- === spatial ===

-- spatial module (PORTED) --------------------------------------------------
-- Uniform-grid broad phase, ported verbatim from runtime/spatial.lua: it
-- is pure Lua with no engine dependency, so Love2D games get the real
-- thing, not a stub.

spatial = {}
function spatial_err(fn_name, arg, expected, got)
  error(string.format("spatial.%s: arg %s must be %s, got %s",
    fn_name, tostring(arg), expected, got), 3)
end
function spatial_check_num(fn_name, arg, v)
  if type(v) ~= "number" then spatial_err(fn_name, arg, "a number", type(v)) end
  if v ~= v or v == math.huge or v == -math.huge then
    spatial_err(fn_name, arg, "a finite number", tostring(v))
  end
end
function spatial_key_of(cx, cy) return cx .. "," .. cy end
function spatial_range(g, x, y, hw, hh)
  return math.floor((x - hw) / g.cell_w), math.floor((y - hh) / g.cell_h),
         math.floor((x + hw) / g.cell_w), math.floor((y + hh) / g.cell_h)
end
function spatial_place(g, id, x, y, hw, hh)
  local body = g.bodies[id]
  if body then
    for k in pairs(body.cells) do
      local cell = g.cells[k]
      if cell then
        cell[id] = nil
        if next(cell) == nil then g.cells[k] = nil end
      end
    end
  end
  local cells = {}
  local cx0, cy0, cx1, cy1 = spatial_range(g, x, y, hw, hh)
  for cx = cx0, cx1 do
    for cy = cy0, cy1 do
      local k = spatial_key_of(cx, cy)
      local cell = g.cells[k]
      if not cell then cell = {}; g.cells[k] = cell end
      cell[id] = true
      cells[k] = true
    end
  end
  g.bodies[id] = { x = x, y = y, hw = hw, hh = hh, cells = cells }
end
function spatial.new(cell_w, cell_h)
  spatial_check_num("new", 1, cell_w)
  spatial_check_num("new", 2, cell_h)
  if cell_w <= 0 or cell_h <= 0 then
    error("spatial.new: cell sizes must be > 0", 3)
  end
  return { cell_w = cell_w, cell_h = cell_h, bodies = {}, cells = {} }
end
function spatial.insert(g, id, x, y, w, h)
  if id == nil then spatial_err("insert", 2, "a non-nil id", "nil") end
  spatial_check_num("insert", 5, w)
  spatial_check_num("insert", 6, h)
  if w <= 0 or h <= 0 then error("spatial.insert: w and h must be > 0", 3) end
  spatial_place(g, id, x + w / 2, y + h / 2, w / 2, h / 2)
end
function spatial.insert_circle(g, id, x, y, r)
  if id == nil then spatial_err("insert_circle", 2, "a non-nil id", "nil") end
  spatial_check_num("insert_circle", 5, r)
  if r <= 0 then error("spatial.insert_circle: r must be > 0", 3) end
  spatial_place(g, id, x, y, r, r)
end
function spatial.move(g, id, x, y)
  local body = g.bodies[id]
  if not body then error("spatial.move: unknown id " .. tostring(id), 3) end
  spatial_place(g, id, x, y, body.hw, body.hh)
end
function spatial.remove(g, id)
  local body = g.bodies[id]
  if not body then return end
  for k in pairs(body.cells) do
    local cell = g.cells[k]
    if cell then
      cell[id] = nil
      if next(cell) == nil then g.cells[k] = nil end
    end
  end
  g.bodies[id] = nil
end
function spatial_query(g, cx, cy, hw, hh)
  local cx0, cy0, cx1, cy1 = spatial_range(g, cx, cy, hw, hh)
  local out, n, seen = {}, 0, nil
  for cx_i = cx0, cx1 do
    for cy_i = cy0, cy1 do
      local cell = g.cells[spatial_key_of(cx_i, cy_i)]
      if cell then
        for id in pairs(cell) do
          if seen == nil then seen = {} end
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
function spatial.query_rect(g, rect)
  return spatial_query(g, rect.x + rect.w / 2, rect.y + rect.h / 2,
                       rect.w / 2, rect.h / 2)
end
function spatial.query_circle(g, circ)
  return spatial_query(g, circ.x, circ.y, circ.r, circ.r)
end
function spatial.count(g)
  local n = 0
  for _ in pairs(g.bodies) do n = n + 1 end
  return n
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "spatial",
  install = function(S)
    S.spatial = spatial
    S.__domains.spatial = spatial
  end,
}
