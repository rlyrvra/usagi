-- editor_lib.lua (v1.0)
--
-- The pure level-model helpers behind the native editor attempt
-- (examples/impactjs/editor.lua, docs/0108-native-editor.md). The level
-- shape is Weltmeister's (docs/0105): layers[{name, width, height,
-- tilesize, tilesetName?, tiles}] with 1-based tile ids (0 = empty) and
-- entities[{type, x, y (CENTER coords), settings}]. Keeping the helpers
-- pure (no gfx/input) lets the headless suite drive the model contract
-- while the editor itself runs windowed.

local editor_lib = {}

editor_lib.ENTITY_SIZES = {
  Player = { w = 12, h = 14 },
  Coin = { w = 8, h = 8 },
}

editor_lib.ENTITY_PALETTE = { "Player", "Coin" }

---A blank level: one empty tile layer + an empty collision layer.
function editor_lib.new_level(w, h, tilesize, tileset_name)
  local n = w * h
  local level = {
    entities = {},
    layers = {
      {
        name = "tiles",
        width = w,
        height = h,
        tilesize = tilesize,
        tilesetName = tileset_name,
        tiles = {},
      },
      {
        name = "collision",
        width = w,
        height = h,
        tilesize = tilesize,
        tiles = {},
      },
    },
  }
  for i = 1, n do
    level.layers[1].tiles[i] = 0
    level.layers[2].tiles[i] = 0
  end
  return level
end

---1-based flat index for (tx, ty) on a layer; nil out of bounds.
function editor_lib.tile_index(layer, tx, ty)
  if tx < 0 or ty < 0 or tx >= layer.width or ty >= layer.height then
    return nil
  end
  return ty * layer.width + tx + 1
end

function editor_lib.tile_get(layer, tx, ty)
  local i = editor_lib.tile_index(layer, tx, ty)
  if not i then return nil end
  return layer.tiles[i] or 0
end

function editor_lib.tile_set(layer, tx, ty, id)
  local i = editor_lib.tile_index(layer, tx, ty)
  if not i then return false end
  layer.tiles[i] = id
  return true
end

---Finds a layer by name; nil when missing.
function editor_lib.layer_by_name(level, name)
  for _, layer in ipairs(level.layers or {}) do
    if layer.name == name then return layer end
  end
  return nil
end

---Places an entity (center coords, the Weltmeister convention).
function editor_lib.add_entity(level, entity_type, cx, cy, settings)
  local ent = {
    type = entity_type,
    x = math.floor(cx),
    y = math.floor(cy),
    settings = settings or {},
  }
  level.entities[#level.entities + 1] = ent
  return ent
end

---Removes an entity (by reference) from the level.
function editor_lib.remove_entity(level, ent)
  for i, e in ipairs(level.entities) do
    if e == ent then
      table.remove(level.entities, i)
      return true
    end
  end
  return false
end

---The entity's AABB from center coords + the known size table.
---Returns (x0, y0, x1, y1) screen-space-agnostic, or nil for unknown types.
function editor_lib.entity_box(ent)
  local size = editor_lib.ENTITY_SIZES[ent.type]
  if not size then return nil end
  local x0 = ent.x - size.w / 2
  local y0 = ent.y - size.h / 2
  return x0, y0, x0 + size.w, y0 + size.h
end

---Point-in-entity test (world coords). Returns the entity or nil.
function editor_lib.entity_at(level, wx, wy)
  local best = nil
  for _, ent in ipairs(level.entities) do
    local x0, y0, x1, y1 = editor_lib.entity_box(ent)
    if x0 and wx >= x0 and wx < x1 and wy >= y0 and wy < y1 then
      best = ent -- last match wins: topmost entity
    end
  end
  return best
end

---Moves an entity so its CENTER lands on (cx, cy).
function editor_lib.move_entity(ent, cx, cy)
  ent.x = math.floor(cx)
  ent.y = math.floor(cy)
end

return editor_lib
