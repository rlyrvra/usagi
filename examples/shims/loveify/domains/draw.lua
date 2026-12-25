-- === draw (ported) ===

-- Ported verbatim from runtime/draw.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- draw — per-frame draw queue with layers, z, and y-sort.
--
-- Global `draw`, no `require` needed. Queue DESCRIPTORS (plain tables, no
-- closures) from `_update` or `_draw`, then call `draw.flush()` once per
-- frame in `_draw`: entries sort by declared layer order, then z, then y
-- (the top-down y-sort), then insertion order, and draw through the
-- engine's normal immediate calls — same-call batches still batch.
--
--   -- once, in _init:
--   draw.layers("floor", "world", "fx", "ui")
--   -- in _update or _draw:
--   draw.queue({ img = "player", x = p.x, y = p.y, layer = "world" })
--   draw.queue({ img = "tree", x = t.x, y = t.y, layer = "world" })
--   draw.queue({ img = "shadow", x = p.x, y = p.y, layer = "floor" })
--   draw.queue({ kind = "custom", key = "draw_boss_aura",
--                owner = State, layer = "fx", z = 5 })
--   -- in _draw, after all queues:
--   draw.flush()
--
-- Descriptor kinds v1 (the FIRST matching key names the kind):
--   { img = "name", x, y, alpha?, layer?, z?, y? }
--   { spr = index, x, y, alpha?, layer?, z?, y? }
--   { rect_fill = { x, y, w, h }, color, alpha?, layer?, z? }
--   { circ_fill = { x, y, r }, color, alpha?, layer?, z? }
--   { text = "str", x, y, color?, alpha?, layer?, z? }
--   { kind = "custom", key = "draw_x", owner?, layer?, z?, ... }
--     - resolved at flush as `owner[key](entry)`; `owner` defaults to the
--       globals (so a bare `key = "draw_boss_aura"` resolves
--       `State.draw_boss_aura` when State is a global). Keys, not
--       closures: dump-safe and reload-safe.
--
-- Sort rule (locked, stable): (layer_index, z, y, insertion) ascending —
-- `y` defaults to the entry's draw y when it has one. Entries are
-- consumed by flush (the queue is per-frame by design). `draw.clear()`
-- drops everything queued; `draw.clear(layer)` drops one layer's entries.
--
-- Reload behavior: the queue is per-frame scratch, so there is nothing to
-- preserve; the layer declaration re-runs in `_init` (or the entry chunk)
-- on reload, exactly like any other top-level setup. F5 resets.
--
-- Queue-point rule when `fixed_update` is set: `_update` runs N times per
-- rendered frame, so queueing from `_update` queues N copies. Queue from
-- `_draw` (once per frame) or rely on flush() consuming the queue.

local draw = {}

local T = {
  layer_names = nil,  -- dense array: declared order
  layer_index = nil,  -- name -> 1-based index
  queue = {},         -- dense array of entries
  insertion = 0,      -- monotonic tiebreaker
}

local function err(fn_name, msg)
  error("draw." .. fn_name .. ": " .. msg, 3)
end

---Declares the layer order (bottom first). Call once in `_init` (or at
---the top of the entry chunk) before any queue call. Re-calling replaces
---the order and validates already-queued entries against it.
---@param ... string  layer names in draw order
function draw.layers(...)
  local names = { ... }
  if #names == 0 then
    err("layers", "declare at least one layer name")
  end
  local index = {}
  for i, name in ipairs(names) do
    if type(name) ~= "string" then
      err("layers", "layer names must be strings, got " .. type(name))
    end
    if index[name] then
      err("layers", "duplicate layer name '" .. name .. "'")
    end
    index[name] = i
  end
  T.layer_names = names
  T.layer_index = index
end

-- Resolves an entry's kind from its descriptor keys. Returns
-- (kind_name, error_message).
local function kind_of(entry)
  if entry.kind == "custom" then
    return "custom", nil
  end
  local found = nil
  for _, k in ipairs({ "img", "spr", "rect_fill", "circ_fill", "text" }) do
    if entry[k] ~= nil then
      if found then
        return nil, "multiple kind keys (" .. found .. " + " .. k .. ")"
      end
      found = k
    end
  end
  if found then
    return found, nil
  end
  if entry.kind ~= nil then
    return nil, "unknown kind '" .. tostring(entry.kind) .. "'"
  end
  return nil, "no kind key (img, spr, rect_fill, circ_fill, text, kind = 'custom')"
end

local function layer_of(entry)
  if entry.layer == nil then
    if T.layer_index and #T.layer_names == 1 then
      return T.layer_names[1], T.layer_index[T.layer_names[1]]
    end
    return nil, nil
  end
  local idx = T.layer_index and T.layer_index[entry.layer]
  if not idx then
    local declared = T.layer_names and table.concat(T.layer_names, ", ") or "nothing"
    return nil, "unknown layer '" .. tostring(entry.layer) .. "' (declared: " .. declared
      .. ")"
  end
  return entry.layer, idx
end

---Queues one descriptor for this frame's flush. Validated now (kind,
---layer, basic field shapes) so a typo fails at the queue site, not
---mid-draw.
---@param entry table  a descriptor; see the module header for the shapes
function draw.queue(entry)
  if type(entry) ~= "table" then
    err("queue", "arg 1 must be a descriptor table, got " .. type(entry))
  end
  if not T.layer_names then
    err("queue", "call draw.layers(...) first (once, in _init)")
  end
  local kind, kerr = kind_of(entry)
  if not kind then
    err("queue", kerr)
  end
  local _, lidx = layer_of(entry)
  if not lidx then
    err("queue", "entry needs a 'layer' from the declared set (declared: "
      .. table.concat(T.layer_names, ", ") .. ")")
  end
  if kind == "custom" then
    if type(entry.key) ~= "string" then
      err("queue", "custom entries need a string 'key'")
    end
    if entry.owner ~= nil and type(entry.owner) ~= "table" then
      err("queue", "custom 'owner' must be a table or nil")
    end
  elseif kind == "img" then
    if type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "img entries need numeric x and y")
    end
  elseif kind == "spr" then
    if type(entry.spr) ~= "number" or type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "spr entries need numeric spr, x, y")
    end
  elseif kind == "rect_fill" then
    local r = entry.rect_fill
    if type(r) ~= "table" or type(r.x) ~= "number" or type(r.y) ~= "number"
      or type(r.w) ~= "number" or type(r.h) ~= "number" then
      err("queue", "rect_fill entries need rect_fill = { x, y, w, h }")
    end
    if type(entry.color) ~= "number" then
      err("queue", "rect_fill entries need a numeric color")
    end
  elseif kind == "circ_fill" then
    local c = entry.circ_fill
    if type(c) ~= "table" or type(c.x) ~= "number" or type(c.y) ~= "number"
      or type(c.r) ~= "number" then
      err("queue", "circ_fill entries need circ_fill = { x, y, r }")
    end
    if type(entry.color) ~= "number" then
      err("queue", "circ_fill entries need a numeric color")
    end
  elseif kind == "text" then
    if type(entry.text) ~= "string" or type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "text entries need text, numeric x, y")
    end
  end
  T.insertion = T.insertion + 1
  entry.__insertion = T.insertion
  T.queue[#T.queue + 1] = entry
end

---Drops queued entries: everything (no arg) or one layer's entries.
---@param layer string|nil  layer name, or nil for all
function draw.clear(layer)
  if layer == nil then
    T.queue = {}
    return
  end
  local idx = T.layer_index and T.layer_index[layer]
  if not idx then
    err("clear", "unknown layer '" .. tostring(layer) .. "'")
  end
  local kept = {}
  for _, entry in ipairs(T.queue) do
    local _, lidx = layer_of(entry)
    if lidx ~= idx then
      kept[#kept + 1] = entry
    end
  end
  T.queue = kept
end

---Number of queued entries (debug/testing aid).
---@return integer count
function draw.count()
  return #T.queue
end

---Sorts (layer order, z, y, insertion) and draws every queued entry, then
---consumes the queue. Call ONCE per frame, from `_draw` (draw calls
---outside `_draw` already error — flush inherits that guard through the
---gfx calls it makes).
function draw.flush()
  if not T.layer_names then
    err("flush", "call draw.layers(...) first (once, in _init)")
  end
  local entries = T.queue
  T.queue = {}
  -- Fully-determined sort key = stable order without a stable sort.
  table.sort(entries, function(a, b)
    local _, lai = layer_of(a)
    local _, lbi = layer_of(b)
    lai = lai or 0
    lbi = lbi or 0
    if lai ~= lbi then
      return lai < lbi
    end
    local za = a.z or 0
    local zb = b.z or 0
    if za ~= zb then
      return za < zb
    end
    local ya = a.y or 0
    local yb = b.y or 0
    if ya ~= yb then
      return ya < yb
    end
    return a.__insertion < b.__insertion
  end)
  for _, entry in ipairs(entries) do
    local kind = kind_of(entry)
    if kind == "img" then
      gfx.img(entry.img, entry.x, entry.y, entry.alpha)
    elseif kind == "spr" then
      gfx.spr(entry.spr, entry.x, entry.y, entry.alpha)
    elseif kind == "rect_fill" then
      gfx.rect_fill(entry.rect_fill.x, entry.rect_fill.y, entry.rect_fill.w,
        entry.rect_fill.h, entry.color, entry.alpha)
    elseif kind == "circ_fill" then
      gfx.circ_fill(entry.circ_fill.x, entry.circ_fill.y, entry.circ_fill.r,
        entry.color, entry.alpha)
    elseif kind == "text" then
      gfx.text(entry.text, entry.x, entry.y, entry.color or gfx.COLOR_WHITE,
        entry.alpha)
    elseif kind == "custom" then
      local owner = entry.owner or _G
      local f = owner[entry.key]
      if type(f) ~= "function" then
        err("flush", "custom key '" .. entry.key .. "' is "
          .. type(f) .. " on the owner table, expected a function")
      end
      f(entry)
    end
  end
end

_G.draw = draw
end

-- Domain registration (docs/0114). This section ships inside a
-- do...end block, so its locals are block-scoped; the block's
-- trailing _G.draw publish is bridged into the registry here.
return {
  name = "draw",
  install = function(S)
    S.draw = _G.draw
    S.__domains.draw = _G.draw
  end,
}
