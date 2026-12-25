-- === timer (stub) ===

-- timer module (STUB) ------------------------------------------------------
-- Engine-side subsystem shipped in runtime/timer.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `timer.*` parse and load here but callbacks do not fire.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the scheduler for real (it is pure Lua — pump
-- timer.tick(dt) from love.update) is the recorded follow-up.

timer = {}
function timer.after(sec, fn) return nil end
function timer.after_frames(n, fn) return nil end
function timer.every(sec, fn, opts) return nil end
function timer.cancel(id) end
function timer.clear() end
function timer.pause_all() end
function timer.resume_all() end
function timer.count() return 0 end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "timer",
  install = function(S)
    S.timer = timer
    S.__domains.timer = timer
  end,
}
