---@meta
-- meta/timer.lua (v1.0)
-- usagi timer API stubs for lua-language-server.
-- Declarations only; never executed.

---Callback scheduling that rides the engine's frame loop. Tickers run
---before `_update` each frame with the same scaled dt the game receives,
---so `timer.after(2)` is 2 seconds of game time: `effect.slow_mo` slows
---timers, hitstop and the pause menu freeze them. When the project sets
---`fixed_update`, tickers run once per fixed step instead (see README,
---"Fixed timestep").
---
---State survives live reload (module identity is preserved); callbacks
---may go stale across a reload — re-register in `_init` for anything
---that must be re-armed per session. F5 resets everything.
timer = {}

---Runs `fn` once after `sec` seconds of game time. `sec = 0` fires on
---the next tick. Returns the timer id (pass it to `timer.cancel`).
---@param sec number  seconds to wait (finite; negatives clamp to 0)
---@param fn function  callback, called with no arguments
---@return integer id
function timer.after(sec, fn) end

---Runs `fn` once after `n` engine ticks (frames, or fixed steps when
---`fixed_update` is set). `n = 0` fires on the next tick.
---@param n number  ticks to wait (fractional values floor)
---@param fn function  callback, called with no arguments
---@return integer id
function timer.after_frames(n, fn) end

---Runs `fn` every `sec` seconds until cancelled. Options:
---`{ count = n }` stops after n fires (the timer removes itself);
---`{ immediate = true }` also fires once right now, at registration
---(not counted against `count`). Returns the timer id.
---@param sec number  interval in seconds; must be > 0
---@param fn function  callback, called with no arguments
---@param opts table|nil  `{ count = integer, immediate = boolean }`
---@return integer id
function timer.every(sec, fn, opts) end

---Cancels a pending timer. Nil-safe and idempotent. Legal from inside a
---callback, including the cancelled timer's own.
---@param id integer|nil  id returned by a registration call
function timer.cancel(id) end

---Drops every pending timer. Legal from inside a callback: timers later
---in the current sweep are skipped.
function timer.clear() end

---Pauses every pending timer. Timers registered after this call are not
---paused. Engine-level pauses (pause menu, hitstop) already freeze the
---scheduler; this is for game-level gating (cutscene hold, shop screen).
function timer.pause_all() end

---Resumes every timer paused by `timer.pause_all()`.
function timer.resume_all() end

---Number of pending timers (live, including paused ones). Debug/testing
---aid, not an API contract.
---@return integer count
function timer.count() end
