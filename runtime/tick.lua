-- Frame dispatcher for engine-shipped Lua subsystems.
--
-- Internal, not game-facing: the engine calls `__usagi_tick.run(dt)` once
-- per rendered frame -- or once per fixed step when the project sets
-- `fixed_update` in usagi.conf -- immediately before `_update`, with the
-- same scaled dt `_update` receives. It is skipped under hitstop and while
-- the pause menu is open, together with `_update`.
--
-- Subsystems self-register at module-eval time by appending to `order`:
--
--   local __tick = rawget(_G, "__usagi_tick")
--   if __tick then
--     table.insert(__tick.order, { name = "timer", fn = timer.tick })
--   end
--
-- Order is fixed by wiring order in core/api/mod.rs (setup_api): timer
-- first, then tween, then anim. Runtime files never re-run on live reload,
-- so entries never duplicate; F5 rebuilds the VM and re-runs setup_api, so
-- the seam and its registrations rebuild themselves.
--
-- Errors are NOT swallowed here: a subsystem tick error is a game-visible
-- error and lands in the same overlay/log channel as a `_update` error.

local M = { order = {} }

function M.run(dt)
  for i = 1, #M.order do
    M.order[i].fn(dt)
  end
end

return M
