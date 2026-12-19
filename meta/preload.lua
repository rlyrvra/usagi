---@meta
-- meta/preload.lua (v1.0)
-- usagi preload API stubs for lua-language-server.
-- Declarations only; never executed.

---Spreads file loads across frames for hitch-free loading screens. Files
---load synchronously through the VFS (usagi.read_json / read_text
---semantics); the spread is what removes the hitch. A read error is
---captured into `loader.errors[path]` instead of throwing; step after
---done is a no-op. Loaders live in game state; a reload re-runs the
---creating chunk, so guard creation with a State flag. No tick
---registration - the game calls step() where it wants.
preload = {}

---Creates a loader for `paths` (dense array of data/ paths, in load
---order).
---@param paths table
---@return table loader  `{ results = {}, errors = {}, state = "loading" }`
function preload.new(paths) end

---Loads up to `budget` (default 1) remaining paths. Returns "loading"
---while paths remain, "done" once every path is resolved (captured
---errors count as resolved).
---@param loader table
---@param budget number|nil  max paths this call (default 1)
---@return string state
function preload.step(loader, budget) end

---Load fraction 0..1 (done = 1; errors count as resolved).
---@param loader table
---@return number progress
function preload.progress(loader) end

---"loading" | "done". Done means every path was ATTEMPTED - check
---`loader.errors` for failures.
---@param loader table
---@return string state
function preload.state(loader) end
