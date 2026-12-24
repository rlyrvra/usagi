-- editor_lib.lua (v1.4)
--
-- The pure level-model helpers behind the native editor
-- (examples/impactjs/editor.lua, docs/0108-native-editor.md). The level
-- shape is Weltmeister's (docs/0105): layers[{name, width, height,
-- tilesize, tilesetName?, tiles, visible?}] with 1-based tile ids
-- (0 = empty) and entities[{type, x, y (CENTER coords), settings}].
-- Keeping the helpers pure (no gfx/input) lets the headless suite drive
-- the model contract while the editor itself runs windowed. v1.1 undo
-- primitives (E2.3); v1.2 layer ops (E2.4); v1.3 the inspector's field
-- registry (E2.5); v1.4 the ergonomics helpers (E2.6): map resize,
-- rectangle fill, and the collision overlay's autotile-style edges.

local editor_lib = {}

editor_lib.ENTITY_SIZES = {
  Player = { w = 12, h = 14 },
  Coin = { w = 10, h = 10 }, -- the demo's Coin is 10x10 (the shim spawns it from the class)
}

editor_lib.ENTITY_PALETTE = { "Player", "Coin" }

---The per-type FIELD registry: the fragments the inspector edits
---(docs/0108 E2.5). Each field: key (the settings key written to the
---level JSON - it merges onto the spawned entity and lands in a real
---fragment through the 0107 translation), kind ("number" with
---min/max/step/default, "bool", "enum" with values), and default (what
---an unset settings key resolves to - the class's own value). A project
---extends or replaces entries by mutating this table after require; the
---inspector reads it per entity type at click time.
editor_lib.ENTITY_FIELDS = {
  Player = {
    { key = "jump", kind = "number", min = 80, max = 400, step = 10, default = 240 },
    { key = "accelGround", kind = "number", min = 100, max = 900, step = 20, default = 480 },
    -- gravityFactor / bounciness are the facade's real fragment-backed
    -- scalars (ig_shim maps them onto gravity_factor / bounciness), so the
    -- E2.7 inspector edits actual physics values, not demo stubs.
    { key = "gravityFactor", kind = "number", min = 0, max = 10, step = 1, default = 1 },
    { key = "bounciness", kind = "number", min = 0, max = 1, step = 0.05, default = 0 },
    { key = "w", kind = "number", min = 4, max = 64, step = 2, default = 12 },
    { key = "h", kind = "number", min = 4, max = 64, step = 2, default = 14 },
  },
  Coin = {
    { key = "value", kind = "number", min = 1, max = 9, step = 1, default = 1 },
    { key = "w", kind = "number", min = 4, max = 64, step = 2, default = 10 },
    { key = "h", kind = "number", min = 4, max = 64, step = 2, default = 10 },
  },
}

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

---The entity's AABB from center coords. Per-entity settings w/h (the
---resize the inspector writes) wins over the known size table; unknown
---types without overrides return nil. Settings-free entities (levels
---saved before the inspector) read the size table.
function editor_lib.entity_box(ent)
  local size = editor_lib.ENTITY_SIZES[ent.type]
  local s = ent.settings or {}
  local w = s.w or (size and size.w)
  local h = s.h or (size and size.h)
  if not w or not h then return nil end
  local x0 = ent.x - w / 2
  local y0 = ent.y - h / 2
  return x0, y0, x0 + w, y0 + h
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

-- === undo/redo (0108 E2.3) ===

---Deep-copies plain data (tables, numbers, strings, booleans). The level
---model is plain data by construction, so a snapshot is a full deep copy.
local function deep_copy(v)
  if type(v) ~= "table" then
    return v
  end
  local out = {}
  for k, val in pairs(v) do
    out[k] = deep_copy(val)
  end
  return out
end

---A cursor ring of committed states. After-style: every push records the
---level AS IT IS NOW; undo steps back through the history, redo forward.
---`cap` bounds memory; pushing past it drops the oldest state.
function editor_lib.ring_new(cap)
  return { cap = cap or 40, items = {}, idx = 0 }
end

---Commits the current state: drops the redo tail (a new action invalidates
---the redo branch), appends a deep copy, advances the cursor.
function editor_lib.ring_push(ring, level)
  for i = #ring.items, ring.idx + 1, -1 do
    ring.items[i] = nil
  end
  ring.items[#ring.items + 1] = deep_copy(level)
  if #ring.items > ring.cap then
    table.remove(ring.items, 1)
  end
  ring.idx = #ring.items
end

---Returns a fresh deep copy of the previous state, or nil when already at
---the first committed state. The fresh copy is the contract: undoing and
---redoing repeatedly can never alias ring storage.
function editor_lib.ring_undo(ring)
  if ring.idx <= 1 then
    return nil
  end
  ring.idx = ring.idx - 1
  return deep_copy(ring.items[ring.idx])
end

---Returns a fresh deep copy of the next state, or nil when already at the
---newest committed state.
function editor_lib.ring_redo(ring)
  if ring.idx >= #ring.items then
    return nil
  end
  ring.idx = ring.idx + 1
  return deep_copy(ring.items[ring.idx])
end

-- === layer model ops (0108 E2.4) ===

---Adds a zeroed tile layer matching the level's dims (tilesize copied from
---the first layer, optional tilesetName). Inserted BEFORE the collision
---layer when one exists (newest paintable layer above the rest, collision
---stays last), or appended; 1-based `index` overrides.
function editor_lib.add_layer(level, name, tileset_name, index)
  local base = level.layers[1]
  local layer = {
    name = name,
    width = base.width,
    height = base.height,
    tilesize = base.tilesize,
    tiles = {},
  }
  if tileset_name then
    layer.tilesetName = tileset_name
  end
  for i = 1, base.width * base.height do
    layer.tiles[i] = 0
  end
  local at = index
  if not at then
    at = #level.layers + 1
    for i, l in ipairs(level.layers) do
      if l.name == "collision" then
        at = i
        break
      end
    end
  end
  table.insert(level.layers, at, layer)
  return layer
end

---Removes a layer by 1-based index. Two refusals, both load-bearing: the
---collision layer (the game maps it by name) and the last remaining layer
---(the editor needs one paintable layer).
function editor_lib.remove_layer(level, index)
  local layer = level.layers[index]
  if not layer then
    return false, "no layer at " .. tostring(index)
  end
  if layer.name == "collision" then
    return false, "the collision layer is load-bearing"
  end
  if #level.layers <= 1 then
    return false, "the last layer cannot be removed"
  end
  table.remove(level.layers, index)
  return true
end

---Moves a layer from 1-based `from` to `to`; both must be in range and
---differ. Returns true when the reorder happened.
function editor_lib.reorder_layer(level, from, to)
  local n = #level.layers
  if from < 1 or from > n or to < 1 or to > n or from == to then
    return false
  end
  local layer = table.remove(level.layers, from)
  table.insert(level.layers, to, layer)
  return true
end

---Editor-view-only visibility: the game loads every layer (the shim stays
---format-tolerant), this gates the editor's own draws. A missing field
---reads as visible, so pre-E2.4 levels need no migration.
function editor_lib.layer_visible(layer)
  return layer.visible ~= false
end

function editor_lib.set_layer_visible(layer, vis)
  layer.visible = vis == true
end

-- === the entity inspector (0108 E2.5) ===

---The field list for a type: the registry's table, or {} for unknown
---types (they stay selectable and movable; they just have no form).
function editor_lib.fields_for(entity_type)
  return editor_lib.ENTITY_FIELDS[entity_type] or {}
end

---The field's EFFECTIVE value for an entity: the explicit settings key
---when present, else the field's default. The second return says whether
---the value is an explicit override (the form renders inherited values
---dimmer).
function editor_lib.field_value(ent, field)
  local v = ent.settings[field.key]
  if v == nil then
    return field.default, false
  end
  return v, true
end

---Steps a field by `dir` (-1 or 1): numbers clamp to [min, max], enums
---cycle with wraparound, bools toggle (dir ignored). Commits land in the
---editor's undo ring at the call site.
function editor_lib.field_step(ent, field, dir)
  local v = ent.settings[field.key]
  if field.kind == "number" then
    if type(v) ~= "number" then
      v = field.default or 0
    end
    v = v + (field.step or 1) * (dir >= 0 and 1 or -1)
    if field.min and v < field.min then
      v = field.min
    end
    if field.max and v > field.max then
      v = field.max
    end
    ent.settings[field.key] = v
  elseif field.kind == "enum" then
    local vals = field.values or {}
    if #vals == 0 then
      return nil
    end
    local idx = 1
    for i, name in ipairs(vals) do
      if v == name then
        idx = i
        break
      end
    end
    idx = ((idx - 1 + (dir >= 0 and 1 or -1)) % #vals) + 1
    ent.settings[field.key] = vals[idx]
  else -- bool (and anything unspecified toggles)
    ent.settings[field.key] = not (v == true)
  end
  return ent.settings[field.key]
end

---Resets one field: the explicit settings key is REMOVED (nil), so the
---entity inherits the class's own value again - "reset" means
---"un-override", not "write the default".
function editor_lib.field_reset(ent, field)
  ent.settings[field.key] = nil
  return field.default
end

---Writes an exact value (the Slab inspector's text-input path, 0108 E2.7):
---numbers parse tonumber-tolerant and clamp to [min, max]; enums accept a
---member name (a non-member refuses); bools coerce; nil removes the
---override (the reset semantics). Returns the stored value, or nil when
---the write is refused. Commits land in the editor's undo ring at the
---call site, same as field_step.
function editor_lib.field_set(ent, field, value)
  if field.kind == "number" then
    local v = tonumber(value)
    if v == nil then
      return nil
    end
    if field.min and v < field.min then
      v = field.min
    end
    if field.max and v > field.max then
      v = field.max
    end
    ent.settings[field.key] = v
    return v
  elseif field.kind == "enum" then
    for _, name in ipairs(field.values or {}) do
      if value == name then
        ent.settings[field.key] = name
        return name
      end
    end
    return nil
  elseif value == nil then
    ent.settings[field.key] = nil
    return field.default
  else
    ent.settings[field.key] = value == true or value == "true"
    return ent.settings[field.key]
  end
end

-- === ergonomics (0108 E2.6) ===

---Resizes EVERY layer to w x h, preserving the overlap (top-left
---anchored; cells outside the old bounds zero) and clamping entity
---centers into the new bounds (per-entity sizes respected). Refuses
---degenerate or huge sizes. The tilesize comes from the first layer.
function editor_lib.resize_level(level, w, h)
  if type(w) ~= "number" or type(h) ~= "number" or w < 1 or h < 1 or w > 256 or h > 256 then
    return false, "size must be 1..256"
  end
  w, h = math.floor(w), math.floor(h)
  local ts = (level.layers[1] and level.layers[1].tilesize) or 8
  for _, layer in ipairs(level.layers) do
    local old_w, old_h = layer.width, layer.height
    local tiles = {}
    for y = 0, h - 1 do
      for x = 0, w - 1 do
        local v = 0
        if x < old_w and y < old_h then
          v = layer.tiles[y * old_w + x + 1] or 0
        end
        tiles[y * w + x + 1] = v
      end
    end
    layer.width = w
    layer.height = h
    layer.tiles = tiles
  end
  for _, ent in ipairs(level.entities or {}) do
    local size = editor_lib.ENTITY_SIZES[ent.type]
    local s = ent.settings or {}
    local ew = s.w or (size and size.w) or ts
    local eh = s.h or (size and size.h) or ts
    ent.x = math.floor(math.max(ew / 2, math.min(ent.x or 0, w * ts - ew / 2)))
    ent.y = math.floor(math.max(eh / 2, math.min(ent.y or 0, h * ts - eh / 2)))
  end
  return true
end

---Fills the clamped rectangle (any corner order) with `id` on a layer;
---id 0 erases. Returns the number of cells written.
function editor_lib.fill_rect(layer, ax, ay, bx, by, id)
  local x0, x1 = math.min(ax, bx), math.max(ax, bx)
  local y0, y1 = math.min(ay, by), math.max(ay, by)
  local n = 0
  for ty = y0, y1 do
    for tx = x0, x1 do
      if editor_lib.tile_set(layer, tx, ty, id) then
        n = n + 1
      end
    end
  end
  return n
end

---The open-edge bitmask for a solid collision cell (the autotile-style
---outline the overlay draws): 1 = open north, 2 = east, 4 = south,
---8 = west. A neighbor outside the layer counts open (the world edge
---draws as solid boundary). nil for an empty cell.
function editor_lib.collision_edges(layer, tx, ty)
  if (editor_lib.tile_get(layer, tx, ty) or 0) == 0 then
    return nil
  end
  local mask = 0
  if (editor_lib.tile_get(layer, tx, ty - 1) or 0) == 0 then
    mask = mask + 1
  end
  if (editor_lib.tile_get(layer, tx + 1, ty) or 0) == 0 then
    mask = mask + 2
  end
  if (editor_lib.tile_get(layer, tx, ty + 1) or 0) == 0 then
    mask = mask + 4
  end
  if (editor_lib.tile_get(layer, tx - 1, ty) or 0) == 0 then
    mask = mask + 8
  end
  return mask
end

return editor_lib
