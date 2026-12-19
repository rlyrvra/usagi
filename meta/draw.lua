---@meta
-- meta/draw.lua (v1.0)
-- usagi draw API stubs for lua-language-server.
-- Declarations only; never executed.

---Per-frame draw queue with layers, z, and y-sort. Queue descriptors
---(plain tables, no closures) from `_update` or `_draw`, then call
---`draw.flush()` once per frame in `_draw`: entries sort by declared
---layer order, then z, then y, then insertion order, and draw through the
---engine's normal immediate calls. Entries are consumed by flush.
---Queue from `_draw` when `fixed_update` is set (N updates per frame
---would queue N copies). Nothing survives reload by design (per-frame
---scratch); F5 resets.
draw = {}

---Declares the layer order (bottom first). Call once in `_init` before
---any queue call.
---@param ... string  layer names in draw order
function draw.layers(...) end

---Queues one descriptor for this frame's flush. Validated now so a typo
---fails at the queue site. Kinds: `{ img = "name", x, y, alpha? }`,
---`{ spr = index, x, y, alpha? }`,
---`{ rect_fill = { x, y, w, h }, color }`,
---`{ circ_fill = { x, y, r }, color }`,
---`{ text = "str", x, y, color? }`,
---`{ kind = "custom", key = "draw_x", owner?, ... }` (resolved at flush
---as `owner[key](entry)`, owner defaults to the globals). Every entry
---takes `layer` (required when more than one layer is declared),
---optional `z` (default 0), and `y` overrides the sort y.
---@param entry table
function draw.queue(entry) end

---Drops queued entries: everything (nil) or one layer's entries.
---@param layer string|nil
function draw.clear(layer) end

---Number of queued entries (debug/testing aid).
---@return integer count
function draw.count() end

---Sorts (layer order, z, y, insertion) and draws every queued entry, then
---consumes the queue. Call ONCE per frame, from `_draw`.
function draw.flush() end
