-- anim — sprite-clip animation machines that ride the engine's frame loop.
--
-- Global `anim`, no `require` needed. Machines are PLAIN tables (no
-- functions: `usagi.dump` prints them and they satisfy the save-shape
-- rules), advanced by the engine's subsystem seam right after `tween` and
-- before `_update` with the same scaled dt the game receives — or
-- advanced by hand per machine when the game wants manual control.
--
--   State.player_anim = anim.new_machine({
--     idle = { frames = { 1, 2, 3, 4 }, fps = 6, loop = true },
--     walk = { frames = { 10, 11, 12, 11 }, fps = 10, loop = true },
--     boom = { frames = { 20, 21, 22 }, fps = 14, loop = false,
--              on_complete = "despawn" },   -- State key, not a closure
--   })
--   anim.auto(State.player_anim)            -- optional: the seam ticks it
--   anim.play(State.player_anim, "walk")
--   anim.update(State.player_anim)          -- advance manually instead
--   gfx.spr(anim.frame(State.player_anim), x, y)
--
-- `on_complete` is a STRING KEY resolved against the machine's owner table
-- (set via `anim.play(m, "boom", State)`) at fire time — reload-safe and
-- dump-friendly; a missing key errors naming it. Sprite indices are
-- `gfx.spr`-style: 1-based `SPRITE_SIZE` cells of `sprites.png`.
--
-- Reload behavior: machines live in game state (module identity keeps the
-- auto registry), so playback position survives a save; clips may be
-- redefined by re-running `anim.new_machine` in the edited chunk. F5
-- resets everything.
--
-- House rules: shape-check args, error(..., 3) so the reported line is
-- the user's call site.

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
local __tick = rawget(_G, "__usagi_tick")
if __tick then
  table.insert(__tick.order, { name = "anim", fn = anim.tick })
end

return anim
