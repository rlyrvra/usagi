-- tween — value animation that rides the engine's frame loop.
--
-- Global `tween`, no `require` needed. Tickers run through the engine's
-- subsystem seam right after `timer` and before `_update`, with the same
-- scaled dt the game receives, so tweens slow down under `effect.slow_mo`
-- and freeze under hitstop and the pause menu like everything else.
--
--   tween.to(player, "x", { to = 320, time = 0.8, ease = "sine_in_out" })
--   tween.to(panel, { "y", "alpha" }, { to = { 40, 1 }, time = 0.3 })
--   local id = tween.to(sfx_vol, { to = 0, time = 1.0, on_done = stop_music })
--   tween.stop(id) / tween.stop_all(target) / tween.count(target)
--
-- Reload behavior: the scheduler's state lives in the module table (module
-- identity survives live reload), and eases are resolved BY NAME from
-- `util.ease` on every tick — editing an ease applies to in-flight tweens
-- on the next save. An unknown ease name errors once at call time, never
-- per frame. `on_done` may go stale across a reload like any callback.
-- F5 resets everything.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

local tween = {}

local T = { next_id = 1, live = {} }

-- The fallback when an in-flight tween's ease name is edited away (a live
-- reload removed it from util.ease): linear, rather than erroring per frame.
local function linear(a, b, p)
  return a + (b - a) * p
end

-- live[id] = {
--   target = table, fields = {names}, from = {values}, to = {values},
--   t = seconds elapsed, time = duration seconds,
--   ease = util.ease name string, on_done = fn | nil,
--   stolen = { [field_name] = true }   (fields taken by a later tween)
-- }

local function err(fn_name, arg, expected, got)
  error(
    string.format("tween.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
    3
  )
end

local function check_num(fn_name, arg, v)
  if type(v) ~= "number" then
    err(fn_name, arg, "a number", type(v))
  end
  if v ~= v or v == math.huge or v == -math.huge then
    err(fn_name, arg, "a finite number", tostring(v))
  end
end

---Starts a tween on `target`'s numeric fields. `fields` is one field name
---(with `opts.to` a number) or an array of names (with `opts.to` an array
---of numbers in the same order). Options:
---`to` (required) — destination value(s);
---`time` (required) — duration in game seconds, > 0;
---`ease` (optional) — a `util.ease` function name, default "sine_out";
---validated once here, resolved by name again every tick (reload-safe);
---`on_done` (optional) — fires once after the values land on normal
---completion (not after `tween.stop` or a total field takeover).
---Returns the tween id.
---@param target table  table whose fields are animated
---@param fields string|string[]  field name or array of field names
---@param opts table  `{ to, time, ease?, on_done? }`
---@return integer id
function tween.to(target, fields, opts)
  if type(target) ~= "table" then
    err("to", 1, "a table", type(target))
  end
  local names = {}
  if type(fields) == "string" then
    names[1] = fields
  elseif type(fields) == "table" then
    for i, f in ipairs(fields) do
      if type(f) ~= "string" then
        err("to", 2, "an array of field names", "non-string at index " .. i)
      end
      names[i] = f
    end
    if #names == 0 then
      err("to", 2, "at least one field name", "an empty array")
    end
  else
    err("to", 2, "a field name or array of names", type(fields))
  end
  if type(opts) ~= "table" then
    err("to", 3, "a table", type(opts))
  end
  local time = opts.time
  check_num("to", "opts.time", time)
  if time <= 0 then
    error("tween.to: opts.time must be > 0, got " .. tostring(time), 3)
  end
  local ease_name = opts.ease or "sine_out"
  if type(ease_name) ~= "string" then
    err("to", "opts.ease", "a string (a util.ease name)", type(ease_name))
  end
  -- Unknown name errors ONCE here, at call time, never per frame.
  if type(util.ease[ease_name]) ~= "function" then
    error("tween.to: unknown ease '" .. tostring(ease_name) .. "' (see util.ease)", 3)
  end
  local dest = opts.to
  local from, to_vals
  if #names == 1 then
    check_num("to", "opts.to", dest)
    from = { target[names[1]] }
    to_vals = { dest }
  else
    if type(dest) ~= "table" or #dest ~= #names then
      err("to", "opts.to", "an array of " .. #names .. " numbers", type(dest))
    end
    from, to_vals = {}, {}
    for i, f in ipairs(names) do
      check_num("to", "opts.to[" .. i .. "]", dest[i])
      from[i] = target[f]
      to_vals[i] = dest[i]
    end
  end
  for i, f in ipairs(names) do
    if type(from[i]) ~= "number" then
      error(
        string.format(
          "tween.to: target field '%s' is %s, not a number",
          f, type(from[i])
        ),
        3
      )
    end
  end

  -- Last-wins on duplicate field writes: mark every earlier live tween's
  -- overlapping field as stolen. A tween whose every field is stolen
  -- removes itself (its on_done does not fire — it never landed anything).
  for id, e in pairs(T.live) do
    if e.target == target then
      for _, f in ipairs(names) do
        e.stolen[f] = true
      end
    end
  end

  local id = T.next_id
  T.next_id = id + 1
  T.live[id] = {
    target = target,
    fields = names,
    from = from,
    to = to_vals,
    t = 0,
    time = time,
    ease = ease_name,
    on_done = opts.on_done,
    stolen = {},
  }
  -- Self-check: if this call stole every field of an earlier tween, drop
  -- that tween now so count() stays honest.
  for old_id, e in pairs(T.live) do
    local all_stolen = true
    for _, f in ipairs(e.fields) do
      if not e.stolen[f] then
        all_stolen = false
        break
      end
    end
    if all_stolen then
      T.live[old_id] = nil
    end
  end
  return id
end

---Stops one tween (by id). Nil-safe and idempotent. `on_done` does not
---fire for stopped tweens.
---@param id integer|nil  id returned by tween.to
function tween.stop(id)
  if id ~= nil then
    T.live[id] = nil
  end
end

---Stops every tween driving `target`'s fields.
---@param target table
function tween.stop_all(target)
  for id, e in pairs(T.live) do
    if e.target == target then
      T.live[id] = nil
    end
  end
end

---Number of live tweens driving `target` (debug/testing aid).
---@param target table
---@return integer count
function tween.count(target)
  local n = 0
  for _, e in pairs(T.live) do
    if e.target == target then
      n = n + 1
    end
  end
  return n
end

---Engine tick. Called by the subsystem seam with the scaled dt — do not
---call from game code; the engine owns the cadence.
function tween.tick(dt)
  -- Fire sweep: collect finished ids first, fire their on_done after the
  -- value writes, so an on_done that starts another tween cannot re-enter
  -- this tick's writes (it lands next tick, same rule as timer).
  local done = nil
  for id, e in pairs(T.live) do
    e.t = e.t + dt
    local p = e.t >= e.time and 1 or (e.t / e.time)
    -- Ease resolved by NAME every tick: an edited ease applies to
    -- in-flight tweens on the next save. A name edited away mid-flight
    -- falls back to linear rather than erroring per frame.
    local f = (util.ease and util.ease[e.ease]) or linear
    local any = false
    for i, field in ipairs(e.fields) do
      if not e.stolen[field] then
        e.target[field] = f(e.from[i], e.to[i], p)
        any = true
      end
    end
    if p >= 1 then
      T.live[id] = nil
      if any and e.on_done then
        done = done or {}
        done[#done + 1] = e.on_done
      end
    end
  end
  if done then
    for i = 1, #done do
      done[i]()
    end
  end
end

-- Subsystem registration (see runtime/tick.lua). Wired after timer, before
-- anim: the seam order is timer -> tween -> anim.
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "tween", fn = tween.tick })
end

return tween
