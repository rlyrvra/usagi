function _init()
  -- Live reload re-runs your Lua on every save but keeps `State` and never
  -- calls `_init`. Mutable state goes in one capitalized global: create it
  -- with `State = State or {}` and grow it with `State.x = State.x or
  -- default` so fields added mid-session appear without pressing F5.
  State = {}
end

function _update(dt)
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Usagi!", 10, 10, gfx.COLOR_WHITE)
end

-- Reload-friendly rules (see README "Writing Reload-Friendly Scripts"):
--   * Top level only DECLARES: locals, functions, requires, data reads.
--     Actions go in `_init` or the callbacks.
--   * Modules hold no mutable state; counters and caches live in `State`.
--   * Classes live in their own module: the module table keeps its identity
--     across reloads, so spawned objects pick up your edited methods.
--   * Store keys rather than closures in `State` — closures go stale.
