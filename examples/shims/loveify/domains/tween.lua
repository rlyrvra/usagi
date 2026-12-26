-- === tween (ported) ===

-- tween module (PORTED) -----------------------------------------------------
-- Value animation that rides the frame loop, ported verbatim from
-- runtime/tween.lua (251 lines): it is pure Lua, so Love2D games get the
-- real ticker, not the documented stub. Eases are resolved BY NAME from
-- util.ease on every tick; the values land on the target table as the
-- core wiring pumps tween_tick(scaled_dt) inside the hitstop gate (the
-- engine seam runs it right after timer, before `_update` — see the
-- wiring block at the file tail).

-- ---- verbatim from runtime/tween.lua (v1.0) -------------------------------

local tween = {}

local T = { next_id = 1, live = {} }

-- shim approx (util.ease): tween validates ease names against util.ease at
-- call time and re-resolves them BY NAME on every tick (the reload
-- contract). The shim's util domain port predates util.ease (the engine's
-- runtime/util.lua ships it at :214), so this port installs the engine's
-- ease set onto util.ease when it is missing — same formulas, verbatim
-- from runtime/util.lua :216-289. When util is absent entirely (tween
-- packed without the util domain), a bare registry table is seeded first.
if type(util) ~= "table" then util = {} end
if util.ease == nil then
  util.ease = {}

  -- Sine ease-in
  function util.ease.sine_in(a, b, progress)
    return a + (b - a) * (1 - math.cos(progress * math.pi * 0.5))
  end

  -- Sine ease-out
  function util.ease.sine_out(a, b, progress)
    return a + (b - a) * math.sin(progress * math.pi * 0.5)
  end

  -- Sine ease-in-out
  function util.ease.sine_in_out(a, b, progress)
    return a + (b - a) * (-(math.cos(math.pi * progress) - 1) * 0.5)
  end

  -- Circular ease-in
  function util.ease.circ_in(a, b, progress)
    return a + (b - a) * (1 - math.sqrt(1 - progress ^ 2))
  end

  -- Circular ease-out
  function util.ease.circ_out(a, b, progress)
    return a + (b - a) * math.sqrt(1 - (progress - 1) ^ 2)
  end

  -- Circular ease-in-out
  function util.ease.circ_in_out(a, b, progress)
    local t
    if progress < 0.5 then
      t = 0.5 * (1 - math.sqrt(1 - (2 * progress) ^ 2))
    else
      t = 0.5 * (math.sqrt(1 - (2 * progress - 2) ^ 2) + 1)
    end

    return a + (b - a) * t
  end

  -- Exponential ease-in
  function util.ease.expo_in(a, b, progress)
    if progress == 0 then
      return a
    end

    return a + (b - a) * 2 ^ (10 * progress - 10)
  end

  -- Exponential ease-out
  function util.ease.expo_out(a, b, progress)
    if progress == 1 then
      return b
    end

    return a + (b - a) * (1 - 2 ^ (-10 * progress))
  end

  -- Exponential ease-in-out
  function util.ease.expo_in_out(a, b, progress)
    if progress == 0 then
      return a
    end
    if progress == 1 then
      return b
    end

    local t

    if progress < 0.5 then
      t = 0.5 * 2 ^ (20 * progress - 10)
    else
      t = 1 - 0.5 * 2 ^ (-20 * progress + 10)
    end

    return a + (b - a) * t
  end
end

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
-- shim note: verbatim and intentionally kept — the shim registry carries
-- no `__usagi_tick` seam, so this is a no-op. The shim pumps the ticker
-- through the registry-global tween_tick(dt) below (wired by core.lua).
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "tween", fn = tween.tick })
end

-- Registry-global pump entry for core.lua's wiring (the effect_tick
-- precedent: core pre-seeds a no-op, the domain overwrites it, the wiring
-- calls it unconditionally). Advances every live tween with the same
-- scaled dt `_update` receives.
function tween_tick(dt)
  tween.tick(dt)
end

-- === core wiring (the lines core.lua must add; docs/0114 registry style) ===
-- 1. PACKED_ORDER: "tween" is already listed (index 9) — no change. The
--    util domain must pack before tween (index 4 in the default list; the
--    shim approx above seeds util.ease when util is missing entirely).
-- 2. Pre-seeded frame state (next to `effect_tick = function(_dt) end`):
--      tween_tick = function(_dt) end
-- 3. love.update, INSIDE the `if efx.hitstop_left == 0` gate, immediately
--    before `_G._update(scaled_dt)`, right after timer_tick(scaled_dt):
--      tween_tick(scaled_dt)

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "tween",
  install = function(S)
    S.tween = tween
    S.__domains.tween = tween
  end,
}
