-- === anim (ported) ===

-- anim module (PORTED) ------------------------------------------------------
-- Sprite-clip animation machines, ported verbatim from runtime/anim.lua
-- (272 lines): it is pure Lua with no engine dependency, so Love2D games
-- get the real machines, not the documented stub. Machines are PLAIN
-- tables; the core wiring advances every auto-registered machine through
-- anim_tick(scaled_dt) inside the hitstop gate (the engine seam runs it
-- right after tween, before `_update` — see the wiring block at the file
-- tail). Manual `anim.update(m, dt)` still works per machine.

-- ---- verbatim from runtime/anim.lua (v1.0) --------------------------------

local anim = {}

local T = { auto = {} } -- auto = weak-keyed set of machines the seam ticks
-- Weak keys: a machine the game drops stops being ticked without an
-- explicit unregister and without pinning it from the engine side.
setmetatable(T.auto, { __mode = "k" })

local function is_machine(m)
  return type(m) == "table" and type(m.clips) == "table"
end

local function err(fn_name, arg, expected, got)
  error(
    string.format("anim.%s: arg %s must be %s, got %s", fn_name, tostring(arg), expected, got),
    3
  )
end

local function check_machine(fn_name, arg_idx, m)
  if not is_machine(m) then
    err(fn_name, arg_idx, "a machine (anim.new_machine)", type(m))
  end
end

---Builds an animation machine from clip definitions. Each clip:
---`frames` (required) — dense array of `gfx.spr` sprite indices;
---`fps` (required, > 0) — frames per second;
---`loop` (optional, default false) — restart after the last frame;
---`on_complete` (optional) — string key resolved against the owner table
---when a non-looping clip ends. Returns the machine (a plain table).
---@param defs table  `{ name = { frames, fps, loop?, on_complete? } }`
---@return table machine
function anim.new_machine(defs)
  if type(defs) ~= "table" then
    err("new_machine", 1, "a table of clip definitions", type(defs))
  end
  local clips = {}
  for name, clip in pairs(defs) do
    if type(name) ~= "string" then
      err("new_machine", 1, "string clip names", type(name))
    end
    if type(clip) ~= "table" then
      error("anim.new_machine: clip '" .. name .. "' must be a table", 3)
    end
    if type(clip.frames) ~= "table" or #clip.frames == 0 then
      error("anim.new_machine: clip '" .. name .. "' needs a non-empty frames array", 3)
    end
    for i, f in ipairs(clip.frames) do
      if type(f) ~= "number" then
        error(
          "anim.new_machine: clip '"
            .. name
            .. "' frames["
            .. i
            .. "] must be a sprite index (number), got "
            .. type(f),
          3
        )
      end
    end
    local fps = clip.fps
    if type(fps) ~= "number" or fps ~= fps or fps <= 0 or fps == math.huge then
      error("anim.new_machine: clip '" .. name .. "' needs an fps > 0", 3)
    end
    if clip.on_complete ~= nil and type(clip.on_complete) ~= "string" then
      error(
        "anim.new_machine: clip '" .. name .. "' on_complete must be a string key (an owner table field name)",
        3
      )
    end
    clips[name] = {
      frames = clip.frames,
      fps = fps,
      loop = clip.loop == true,
      on_complete = clip.on_complete,
    }
  end
  return {
    clips = clips,
    current = nil,
    t = 0,
    frame_idx = 1,
    owner = nil,
    done = false,
  }
end

---Marks a machine for engine ticking: the subsystem seam advances it every
---frame (or fixed step) with the scaled dt. Idempotent per machine.
---Machines dropped from game state stop being ticked (the registry holds
---weak references).
---@param machine table
function anim.auto(machine)
  check_machine("auto", 1, machine)
  T.auto[machine] = true
end

---Stops the seam from ticking a machine. Manual `anim.update` still works.
---@param machine table
function anim.halt(machine)
  check_machine("halt", 1, machine)
  T.auto[machine] = nil
end

---Starts (or restarts) a clip: position resets to its first frame,
---`done` clears. `owner` (optional) is the table `on_complete` keys
---resolve against — typically your `State`; it sticks on the machine for
---later plays until changed.
---@param machine table
---@param name string  clip name from `anim.new_machine`
---@param owner table|nil  table backing `on_complete` keys
function anim.play(machine, name, owner)
  check_machine("play", 1, machine)
  if type(name) ~= "string" then
    err("play", 2, "a clip name", type(name))
  end
  local clip = machine.clips[name]
  if not clip then
    error(
      "anim.play: unknown clip '"
        .. name
        .. "' (machine defines: "
        .. table.concat((function()
            local keys = {}
            for k in pairs(machine.clips) do
              keys[#keys + 1] = k
            end
            table.sort(keys)
            return keys
          end)(), ", ")
        .. ")",
      3
    )
  end
  if owner ~= nil and type(owner) ~= "table" then
    err("play", 3, "a table or nil", type(owner))
  end
  machine.current = name
  machine.t = 0
  machine.frame_idx = 1
  machine.done = false
  if owner ~= nil then
    machine.owner = owner
  end
end

---The current clip's sprite index for `gfx.spr` (1-based sheet cells), or
---nil when nothing is playing or the clip just finished holding its last
---frame (a non-looping clip keeps returning its final index after done).
---@param machine table
---@return number|nil sprite_index
function anim.frame(machine)
  check_machine("frame", 1, machine)
  local name = machine.current
  if not name then
    return nil
  end
  local clip = machine.clips[name]
  return clip.frames[machine.frame_idx]
end

---True after a non-looping clip reached its last frame (and its
---on_complete fired, if any). Looping clips are never done. Playing a new
---clip clears it.
---@param machine table
---@return boolean done
function anim.done(machine)
  check_machine("done", 1, machine)
  return machine.done == true
end

---Advances one machine by `dt` (game seconds — the same scaled dt the
---game receives; the seam passes it automatically for auto machines).
---Manual call sites pass their own dt. Fires `on_complete` once when a
---non-looping clip ends.
---@param machine table
---@param dt number  game seconds (e.g. the `_update` dt)
function anim.update(machine, dt)
  check_machine("update", 1, machine)
  if dt == nil then
    err("update", 2, "a dt (seconds)", "nil")
  end
  if type(dt) ~= "number" or dt ~= dt or dt == math.huge or dt == -math.huge then
    err("update", 2, "a finite number", type(dt))
  end
  local name = machine.current
  if not name or machine.done then
    return
  end
  local clip = machine.clips[name]
  local step = 1 / clip.fps
  machine.t = machine.t + dt
  -- Catch up over the step boundary (a low-fps clip advances several
  -- frames under one big dt; the fixed-step cadence never overshoots).
  while machine.t >= step do
    machine.t = machine.t - step
    if machine.frame_idx < #clip.frames then
      machine.frame_idx = machine.frame_idx + 1
    elseif clip.loop then
      machine.frame_idx = 1
    else
      -- Hold the last frame and finish.
      machine.frame_idx = #clip.frames
      machine.done = true
      machine.t = 0
      if clip.on_complete then
        local owner = machine.owner
        if type(owner) ~= "table" or owner[clip.on_complete] == nil then
          error(
            "anim.update: clip '"
              .. name
              .. "' on_complete key '"
              .. clip.on_complete
              .. "' not found on the machine's owner table",
            3
          )
        end
        owner[clip.on_complete]()
      end
      return
    end
  end
end

---Engine tick: advance every machine registered with `anim.auto` with the
---scaled dt. Called by the subsystem seam — do not call from game code.
function anim.tick(dt)
  for m in pairs(T.auto) do
    anim.update(m, dt)
  end
end

-- Subsystem registration (see runtime/tick.lua). Wired after tween: the
-- seam order is timer -> tween -> anim.
-- shim note: verbatim and intentionally kept — the shim registry carries
-- no `__usagi_tick` seam, so this is a no-op. The shim pumps the auto
-- registry through the registry-global anim_tick(dt) below (wired by
-- core.lua).
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "anim", fn = anim.tick })
end

-- Registry-global pump entry for core.lua's wiring (the effect_tick
-- precedent: core pre-seeds a no-op, the domain overwrites it, the wiring
-- calls it unconditionally). Advances every auto machine with the same
-- scaled dt `_update` receives.
function anim_tick(dt)
  anim.tick(dt)
end

-- === core wiring (the lines core.lua must add; docs/0114 registry style) ===
-- 1. PACKED_ORDER: "anim" is already listed (index 10) — no change.
-- 2. Pre-seeded frame state (next to `effect_tick = function(_dt) end`):
--      anim_tick = function(_dt) end
-- 3. love.update, INSIDE the `if efx.hitstop_left == 0` gate, immediately
--    before `_G._update(scaled_dt)`, right after tween_tick(scaled_dt):
--      anim_tick(scaled_dt)

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "anim",
  install = function(S)
    S.anim = anim
    S.__domains.anim = anim
  end,
}
