-- timer — callback scheduling that rides the engine's frame loop.
--
-- Global `timer`, no `require` needed. The scheduler is ticked by the
-- engine's subsystem seam before `_update` each frame, with the same
-- scaled dt the game receives, so `timer.after(2)` is 2 seconds of game
-- time: `effect.slow_mo` slows timers, hitstop and the pause menu freeze
-- them. When the project sets `fixed_update` in usagi.conf, tickers run
-- once per fixed step instead of once per frame (see README, "Fixed
-- timestep") — `timer.after(2)` is then 120 steps regardless of frame
-- rate, and `timer.after_frames(n)` counts steps.
--
-- Reload behavior: the scheduler's state lives in the module table, and
-- module identity survives live reload, so pending timers survive a save.
-- Callbacks may go stale across a reload (they close over the chunk that
-- registered them); re-register in `_init` for anything that must be
-- re-armed per session, and keep cross-frame flags in a `State` global.
-- F5 resets everything (fresh VM).
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site. All registration functions return a timer id;
-- `timer.cancel(id)` is nil-safe and idempotent.

local timer = {}

local T = { next_id = 1, live = {}, sweep = {} }

-- live[id] = {
--   at     = seconds remaining          (time-based entries)
--   every  = interval seconds | nil     (repeating entries re-arm to this)
--   frames = frames remaining | nil     (frame-based entries)
--   count  = fires remaining | nil      (count-limited `every`)
--   fn     = callback
--   paused = bool
-- }

local function err(fn_name, arg, expected, got)
  error(
    string.format("timer.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
    3
  )
end

local function check_num(fn_name, arg_idx, v)
  if type(v) ~= "number" then
    err(fn_name, arg_idx, "a number", type(v))
  end
  if v ~= v or v == math.huge or v == -math.huge then
    err(fn_name, arg_idx, "a finite number", tostring(v))
  end
end

local function check_fn(fn_name, arg_idx, v)
  if type(v) ~= "function" then
    err(fn_name, arg_idx, "a function", type(v))
  end
end

local function insert(entry)
  local id = T.next_id
  T.next_id = id + 1
  T.live[id] = entry
  return id
end

---Runs `fn` once after `sec` seconds of game time. `sec = 0` fires on the
---next tick. Returns the timer id.
---@param sec number  seconds to wait (finite; negatives clamp to 0)
---@param fn function  callback, called with no arguments
---@return integer id
function timer.after(sec, fn)
  check_num("after", 1, sec)
  check_fn("after", 2, fn)
  return insert({ at = math.max(sec, 0), fn = fn, paused = false })
end

---Runs `fn` once after `n` engine ticks (frames, or fixed steps when
---`fixed_update` is set). `n = 0` fires on the next tick. Returns the
---timer id.
---@param n number  ticks to wait (fractional values floor)
---@param fn function  callback, called with no arguments
---@return integer id
function timer.after_frames(n, fn)
  check_num("after_frames", 1, n)
  check_fn("after_frames", 2, fn)
  return insert({ frames = math.max(math.floor(n), 0), fn = fn, paused = false })
end

---Runs `fn` every `sec` seconds until cancelled. Options:
---`{ count = n }` stops after n fires (the timer removes itself);
---`{ immediate = true }` also fires once right now, at registration
---(not counted against `count`). Returns the timer id.
---@param sec number  interval in seconds; must be > 0
---@param fn function  callback, called with no arguments
---@param opts table|nil  `{ count = integer, immediate = boolean }`
---@return integer id
function timer.every(sec, fn, opts)
  check_num("every", 1, sec)
  check_fn("every", 2, fn)
  if sec <= 0 then
    err("every", 1, "a number > 0", tostring(sec))
  end
  if opts ~= nil and type(opts) ~= "table" then
    err("every", 3, "a table or nil", type(opts))
  end
  local count, immediate
  if opts ~= nil then
    count = opts.count
    immediate = opts.immediate
    if count ~= nil then
      if type(count) ~= "number" or count ~= count or count == math.huge or count == -math.huge then
        err("every", "opts.count", "a finite number", type(count))
      end
      count = math.floor(count)
      if count < 1 then
        error("timer.every: opts.count must be >= 1, got " .. tostring(count), 3)
      end
    end
  end
  if immediate then
    fn()
  end
  return insert({
    at = sec,
    every = sec,
    count = count,
    fn = fn,
    paused = false,
  })
end

---Cancels a pending timer. Nil-safe and idempotent: unknown, already
---fired, or already-cancelled ids are no-ops. Legal from inside a
---callback, including the cancelled timer's own.
---@param id integer|nil  id returned by a registration call
function timer.cancel(id)
  if id ~= nil then
    T.live[id] = nil
  end
end

---Drops every pending timer. Legal from inside a callback: timers later
---in the current sweep are skipped.
function timer.clear()
  T.live = {}
end

---Pauses every pending timer. Timers registered after this call are not
---paused. Engine-level pauses (pause menu, hitstop) already freeze the
---seam; this is for game-level gating (cutscene hold, shop screen).
function timer.pause_all()
  for _, e in pairs(T.live) do
    e.paused = true
  end
end

---Resumes every timer paused by `timer.pause_all()`.
function timer.resume_all()
  for _, e in pairs(T.live) do
    e.paused = false
  end
end

---Number of pending timers (live, including paused ones). Debug/testing
---aid, not an API contract.
---@return integer count
function timer.count()
  local n = 0
  for _ in pairs(T.live) do
    n = n + 1
  end
  return n
end

---Engine tick. Called by the subsystem seam with the scaled dt — do not
---call from game code; the engine owns the cadence.
function timer.tick(dt)
  -- Sweep 1: advance every unpaused entry, collect the due ones. A
  -- callback adding a 0 s timer lands in `live` and cannot re-enter this
  -- sweep — it fires next tick (defers one frame by design).
  for id, e in pairs(T.live) do
    if not e.paused then
      if e.frames ~= nil then
        e.frames = e.frames - 1
      else
        e.at = e.at - dt
      end
      local due = (e.frames ~= nil and e.frames <= 0)
        or (e.frames == nil and e.at <= 0)
      if due then
        T.sweep[#T.sweep + 1] = { id = id, e = e }
      end
    end
  end
  -- Sweep 2: fire, in registration order (FIFO — earlier-registered timers
  -- fire first in the same frame; pairs() order is not deterministic, so the
  -- collected entries sort by id first). Entries are dropped from the sweep
  -- before their callback runs, so an error mid-sweep (it surfaces like an
  -- _update error; the engine keeps running) cannot double-fire the rest
  -- later. Cancel-during-callback is legal: before firing and before
  -- re-arming we check that T.live[id] is still this entry.
  local sweep = T.sweep
  if #sweep > 1 then
    table.sort(sweep, function(a, b) return a.id < b.id end)
  end
  local n = #T.sweep
  for i = 1, n do
    local s = T.sweep[i]
    T.sweep[i] = nil
    if T.live[s.id] == s.e then
      s.e.fn()
      if T.live[s.id] == s.e then
        if s.e.every ~= nil then
          if s.e.count ~= nil then
            s.e.count = s.e.count - 1
            if s.e.count <= 0 then
              T.live[s.id] = nil
            else
              s.e.at = s.e.every
            end
          else
            s.e.at = s.e.every
          end
        else
          T.live[s.id] = nil -- one-shot consumed
        end
      end
    end
  end
end

-- Subsystem registration (see runtime/tick.lua). Runtime files evaluate
-- once per VM, so this appends exactly once; F5 rebuilds the VM and the
-- registration with it.
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "timer", fn = timer.tick })
end

return timer
