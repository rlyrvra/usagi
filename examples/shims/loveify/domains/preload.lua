-- === preload (ported) ===

-- Ported verbatim from runtime/preload.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- preload — spread file loads across frames for hitch-free loading screens.
--
-- Global `preload`, no `require` needed. Files load synchronously anyway
-- (usagi.read_json / read_text through the VFS); the SPREAD is what
-- removes the hitch: one path per step keeps each frame cheap while a
-- progress bar draws.
--
--   -- _init
--   State.loader = preload.new({ "levels/01.json", "levels/02.json",
--                                "dialog/intro.txt" })
--   -- _update
--   if preload.step(State.loader) == "done" then
--     State.scene = "title"
--   end
--   -- _draw
--   local p = preload.progress(State.loader)
--   gfx.rect_fill(0, 100, usagi.GAME_W * p, 4, gfx.COLOR_GREEN)
--
-- Contract (locked):
-- - Results land in `loader.results` keyed by path, exactly the
--   usagi.read_json / read_text semantics (JSON -> table, text -> string).
-- - A read error does not throw mid-loading-screen: it is stored in
--   `loader.errors[path]` and `step` keeps going. Check `preload.errors`
--   count (or the table) after done.
-- - `step` after `done` is a no-op (returns "done" forever).
-- - Paths ride the same VFS rules as the data readers: forward-slash,
--   relative to the project's `data/` dir for read_json/read_text.
--
-- Reload behavior: loaders live in game state; a live reload re-runs the
-- chunk that created the loader, so the load restarts from scratch
-- (documented: guard the creation in _init or with a State flag). F5
-- resets. No tick registration — the game calls step() where it wants.
--
-- Queue-point note when `fixed_update` is set: the step budget is per
-- fixed step; call step from `_draw` for a per-frame budget.

local preload = {}

local function err(fn_name, msg)
  error("preload." .. fn_name .. ": " .. msg, 3)
end

---Creates a loader for `paths` (dense array of data/ paths). The order is
---the load order; results/errors fill in as steps run.
---@param paths table  `{ "levels/01.json", "dialog/intro.txt", ... }`
---@return table loader  `{ results = {}, errors = {}, state = "loading" }`
function preload.new(paths)
  if type(paths) ~= "table" then
    err("new", "arg 1 must be an array of data/ paths, got " .. type(paths))
  end
  for i, p in ipairs(paths) do
    if type(p) ~= "string" then
      err("new", "paths[" .. i .. "] must be a string, got " .. type(p))
    end
  end
  return {
    paths = paths,
    next = 1,
    results = {},
    errors = {},
    state = "loading",
  }
end

---Loads up to `budget` (default 1) remaining paths, synchronously. Returns
---the loader state: "loading" while paths remain, "done" once every path
---is resolved (successfully or as a captured error). Calling step after
---done is a no-op.
---@param loader table  from preload.new
---@param budget number|nil  max paths to load this call (default 1)
---@return string state
function preload.step(loader, budget)
  if type(loader) ~= "table" or type(loader.paths) ~= "table" then
    err("step", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  if loader.state == "done" then
    return "done"
  end
  local n = budget or 1
  if type(n) ~= "number" or n ~= n or n < 1 then
    err("step", "budget must be a number >= 1, got " .. tostring(n))
  end
  local total = #loader.paths
  while loader.next <= total and n >= 1 do
    local path = loader.paths[loader.next]
    local ok, result = pcall(function()
      if path:sub(-5) == ".json" then
        return usagi.read_json(path)
      end
      return usagi.read_text(path)
    end)
    if ok then
      loader.results[path] = result
    else
      loader.errors[path] = tostring(result)
    end
    loader.next = loader.next + 1
    n = n - 1
  end
  if loader.next > total then
    loader.state = "done"
  end
  return loader.state
end

---Load fraction 0..1 (done = 1). Progress counts captured errors as
---resolved: the bar reaches the end even when files failed.
---@param loader table
---@return number progress
function preload.progress(loader)
  if type(loader) ~= "table" or type(loader.paths) ~= "table" then
    err("progress", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  local total = #loader.paths
  if total == 0 then
    return 1
  end
  local resolved = loader.next - 1
  if resolved > total then
    resolved = total
  end
  return resolved / total
end

---"loading" | "done". Done means every path was attempted, not that all
---succeeded — check `loader.errors` for failures.
---@param loader table
---@return string state
function preload.state(loader)
  if type(loader) ~= "table" then
    err("state", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  return loader.state or "loading"
end

_G.preload = preload
end

-- Domain registration (docs/0114). This section ships inside a
-- do...end block, so its locals are block-scoped; the block's
-- trailing _G.preload publish is bridged into the registry here.
return {
  name = "preload",
  install = function(S)
    S.preload = _G.preload
    S.__domains.preload = _G.preload
  end,
}
