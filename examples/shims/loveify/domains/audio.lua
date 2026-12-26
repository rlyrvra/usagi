-- === audio (ported) ===

-- audio module (PORTED, replaces the v1 stub) -------------------------------
-- Bus levels between the game's call volume and the voices (P2.2),
-- graduated per meta/audio.lua against the engine source: the pure state
-- machine is a faithful port of src/core/assets/audio/buses/mod.rs (the
-- Buses struct: levels, the linear duck ramp, mute persistence, the
-- per-frame tick), and the API surface + error strings follow
-- src/core/api/audio.rs. Formula: `final = call x master(user level) x
-- bus`. Two buses in v1: "sfx" and "music" (parse errors name the set).
-- Every value clamps to 0..1. `music.mutate` is a per-track game
-- modulator and composes on top of the bus; plain `music.play` resets the
-- modulator but never the bus.
--
-- shim approx (the apply half): the engine pushes bus levels INTO its
-- sfx/music libraries — at PLAY time for sfx (per-call multiply; an
-- in-flight duck never re-touches voice pools, src/core/assets/audio/
-- sfx.rs apply_bus), and live for music (a duck ramp must be audible
-- while it moves, music.rs apply_bus). The shim's sfx/music domains are
-- real ports whose play paths set the call volume straight onto the Love
-- source (sfx.play / sfx.play_ex / music.play / music.loop /
-- music.play_ex), and redefining those real ports is off-limits — so the
-- shim applies a bus level onto the Love sources directly:
--   - the "sfx" bus group is every source in the shim sfx domain's pools
--     (sfx_pools[name].sources); the "music" bus group is the live track
--     (current_music). That mirrors the engine's library split without
--     per-source tagging: the shim's pools ARE the sfx library.
--   - each source's CALL volume is captured once (weak-keyed
--     audio_state.src_call) while the bus is at 1.0 — the one level where
--     the source's volume IS its call volume — so later applies land
--     call x bus instead of clobbering the call factor. Sources first
--     seen while the bus is away from 1.0 are left untouched (no guessed
--     factors): an engine-side duck does not touch in-flight sfx either.
--   - bus_volume / duck / mute / unmute re-apply BOTH buses immediately
--     (the engine's apply_all runs on every direct set, so the effect is
--     audible this frame), and audio_tick re-applies when a duck ramp
--     moves (the engine frame loop's buses.tick -> apply_all contract:
--     a silent frame costs one compare, not library writes).
--   - KNOWN divergence (documented, structural): a play issued AFTER a
--     bus change with no further audio.* call runs at its call volume
--     only — the engine multiplies call x bus at play time; the shim has
--     no play-time hook. During an active ramp the per-tick re-apply
--     corrects live voices to call x level (audible ramp on in-flight
--     sfx, where the engine's in-flight sfx hold their play-time level —
--     the engine hears the ramp on NEW plays; the shim hears it on live
--     voices; one of the two is audible either way).
--   - KNOWN divergence: music.mutate writes the live stream's volume
--     directly (engine: mutate composes on top of the bus). The shim's
--     bus re-apply overwrites a mutate's factor until the next mutate.
-- The master factor is engine-managed (user level) and has no Lua
-- surface; Love 11.5 has no global gain hook, so the shim speaks bus
-- levels only — matching what meta/audio.lua exposes.

audio = {}

-- The Buses state (buses/mod.rs): two levels, the mute memory slot, and
-- the in-flight duck. src_call is shim-only (see the header).
audio_state = {
  sfx = 1.0,
  music = 1.0,
  -- muted: { bus = "sfx"|"music", level = n } or nil. ONE slot, keyed by
  -- bus (the engine's Option<(Bus, f32)>): muting the other bus replaces
  -- the memory; re-muting the same bus keeps the first remembered level.
  muted = nil,
  -- duck: { bus, from, target, t, seconds } or nil (the engine's Duck).
  duck = nil,
  -- Weak-keyed source -> call-volume capture (shim only; see header).
  src_call = setmetatable({}, { __mode = "k" }),
}

-- Rust f32::EPSILON: the ramp-tick "moved" threshold (buses/mod.rs tick).
local F32_EPSILON = 1.1920929e-07

-- Bus::parse (buses/mod.rs): names the valid set on error, verbatim text.
-- shim approx: non-string buses fail mlua's type conversion on the engine
-- ("string expected, got ..."); the shim errors with the same shape first,
-- then falls through to the engine's parse text.
local function parse_bus(bus)
  if type(bus) ~= "string" then
    error("string expected, got " .. type(bus), 2)
  end
  if bus ~= "sfx" and bus ~= "music" then
    error("bus must be \"sfx\" or \"music\", got '" .. bus .. "'", 0)
  end
  return bus
end

-- f32 binding checks (mlua converts args to f32 before the closure runs).
local function check_num_arg(fn_name, arg_name, v)
  if type(v) ~= "number" then
    error(fn_name .. ": " .. arg_name .. " (number expected, got " .. type(v) .. ")", 2)
  end
end

-- f32::clamp(0.0, 1.0). shim approx: a NaN level clamps to 0 here; the
-- engine's f32::clamp would propagate NaN into the voice (Love rejects
-- NaN volumes, so the shim keeps the state machine finite).
local function clamp01(v)
  if v ~= v then
    return 0.0
  end
  if v < 0.0 then return 0.0 end
  if v > 1.0 then return 1.0 end
  return v
end

-- Duck.level (buses/mod.rs): the ramped level for elapsed time t; exact
-- at the end.
local function duck_level(d)
  if d.seconds <= 0 or d.t >= d.seconds then
    return d.target
  end
  return d.from + (d.target - d.from) * (d.t / d.seconds)
end

-- set_level (buses/mod.rs): the raw clamped write.
local function set_level_raw(bus, v)
  v = clamp01(v)
  audio_state[bus] = v
end

-- level (buses/mod.rs): the current level of `bus` (the ramped value
-- while a duck runs).
local function bus_level(bus)
  local d = audio_state.duck
  if d and d.bus == bus then
    return duck_level(d)
  end
  return audio_state[bus]
end

-- set (buses/mod.rs): sets `bus` to `v` directly. Cancels any duck on
-- that bus (a hand set is an intentional override).
local function bus_set(bus, v)
  local d = audio_state.duck
  if d and d.bus == bus then
    audio_state.duck = nil
  end
  set_level_raw(bus, v)
end

-- duck (buses/mod.rs): ramps `bus` toward `target` over `seconds`
-- (linear). Replaces any in-flight duck on the same bus from the current
-- level. A zero-second duck lands immediately (no lingering duck state).
local function bus_duck(bus, target, seconds)
  local from = bus_level(bus)
  target = clamp01(target)
  if seconds <= 0 then
    local d = audio_state.duck
    if d and d.bus == bus then
      audio_state.duck = nil
    end
    set_level_raw(bus, target)
    return
  end
  audio_state.duck = { bus = bus, from = from, target = target, t = 0, seconds = seconds }
end

-- mute (buses/mod.rs): mutes `bus` (level 0), remembering the prior level
-- for `unmute`. Muting an already-muted bus keeps the first remembered
-- level, so mute/mute/unmute restores honestly.
local function bus_mute(bus)
  local m = audio_state.muted
  if m == nil or m.bus ~= bus then
    audio_state.muted = { bus = bus, level = bus_level(bus) }
  end
  bus_set(bus, 0.0)
end

-- unmute (buses/mod.rs): restores the level remembered by `mute` (1.0
-- when there was none). The memory slot only clears when it was THIS
-- bus's (the engine's take_if).
local function bus_unmute(bus)
  local restore = 1.0
  local m = audio_state.muted
  if m and m.bus == bus then
    if m.level > 0 then
      restore = m.level
    end
    audio_state.muted = nil
  end
  bus_set(bus, restore)
end

-- tick (buses/mod.rs): advances the duck ramp by real dt. Returns true
-- when the level CHANGED this tick (the caller re-applies into the
-- voices only then — a silent frame costs one compare).
local function buses_tick(dt)
  local d = audio_state.duck
  if not d then
    return false
  end
  local before = duck_level(d)
  d.t = d.t + (dt > 0 and dt or 0) -- Rust: dt.max(0.0)
  local after = duck_level(d)
  if d.t >= d.seconds then
    -- Ramp finished: land the target as the plain bus level and drop the
    -- duck (future reads stop branching through it).
    local bus, target = d.bus, d.target
    audio_state.duck = nil
    set_level_raw(bus, target)
  end
  return math.abs(before - after) > F32_EPSILON
end

-- === the shim apply half ====================================================
-- apply_all (src/core/api/audio.rs) applied onto Love sources. The "sfx"
-- group is the shim sfx domain's pools (sfx_pools -> pool.sources); the
-- "music" group is the live track (current_music). Both registry globals
-- are guarded: audio packs after sfx/music in the default PACKED_ORDER,
-- but a custom pack may omit them — an absent group just no-ops.
local function group_sources(bus)
  local out = {}
  if bus == "sfx" then
    local pools = sfx_pools
    if type(pools) == "table" then
      for _, pool in pairs(pools) do
        if type(pool) == "table" and type(pool.sources) == "table" then
          for i = 1, #pool.sources do
            out[#out + 1] = pool.sources[i]
          end
        end
      end
    end
  else
    if type(current_music) == "userdata" then
      out[#out + 1] = current_music
    end
  end
  return out
end

-- Pushes one bus level onto its group's sources: volume = call x level.
-- Call factors are captured while the bus is at 1.0 (see the header).
local function apply_bus(bus, level)
  local srcs = group_sources(bus)
  for i = 1, #srcs do
    local s = srcs[i]
    local call = audio_state.src_call[s]
    if call == nil and level == 1.0 then
      local ok, v = pcall(s.getVolume, s)
      if ok and type(v) == "number" then
        call = v
        audio_state.src_call[s] = v
      end
    end
    if call ~= nil then
      -- pcall-guarded: a source the runtime invalidated must not break
      -- the bus set.
      pcall(s.setVolume, s, call * level)
    end
  end
end

-- apply_all (audio.rs :26): applies BOTH bus levels on every direct set
-- (audible this frame, not next tick) and on moved ramp ticks.
local function apply_all()
  apply_bus("sfx", bus_level("sfx"))
  apply_bus("music", bus_level("music"))
end

-- === the meta/audio.lua surface =============================================

---Sets a bus level directly (0..1, clamped). Cancels any duck ramp on that
---bus - a hand set is an intentional override. Audible immediately.
---@param bus string  `"sfx"` or `"music"`
---@param v number    level 0..1
function audio.bus_volume(bus, v)
  bus = parse_bus(bus)
  check_num_arg("audio.bus_volume", "v", v)
  bus_set(bus, v)
  apply_all()
end

---Reads a bus level. While a duck ramp is in flight this is the ramped
---value, not the target.
---@param bus string  `"sfx"` or `"music"`
---@return number
function audio.bus(bus)
  bus = parse_bus(bus)
  return bus_level(bus)
end

---Ramps a bus toward `to` over `seconds` (linear), then holds. Restarts
---from the current level when a new duck replaces it. A zero-second duck
---lands immediately. Dialog pattern: `audio.duck("music", 0.25, 0.6)`.
---@param bus string    `"sfx"` or `"music"`
---@param to number     target level 0..1
---@param seconds number  ramp duration in seconds (>= 0)
function audio.duck(bus, to, seconds)
  bus = parse_bus(bus)
  check_num_arg("audio.duck", "to", to)
  check_num_arg("audio.duck", "seconds", seconds)
  -- Engine validation order (audio.rs duck): bus parse -> to finite ->
  -- seconds finite >= 0; messages verbatim.
  if to ~= to or to == math.huge or to == -math.huge then
    error("audio.duck: target must be finite", 0)
  end
  if seconds ~= seconds or seconds == math.huge or seconds == -math.huge or seconds < 0 then
    error("audio.duck: seconds must be a finite number >= 0", 0)
  end
  bus_duck(bus, to, seconds)
  apply_all()
end

---Mutes a bus (level 0), remembering the prior level. Mute persists until
---`audio.unmute`; muting twice keeps the first remembered level.
---@param bus string  `"sfx"` or `"music"`
function audio.mute(bus)
  bus = parse_bus(bus)
  bus_mute(bus)
  apply_all()
end

---Restores the level remembered by `audio.mute` (1.0 when there was none).
---@param bus string  `"sfx"` or `"music"`
function audio.unmute(bus)
  bus = parse_bus(bus)
  bus_unmute(bus)
  apply_all()
end

---Both bus levels as a table: `{ sfx = n, music = n }` (the ramped values
---while a duck runs).
---@return table
function audio.buses()
  return { sfx = bus_level("sfx"), music = bus_level("music") }
end

-- Registry-global pump entry for core.lua's wiring (the effect_tick
-- precedent: core pre-seeds a no-op, the domain overwrites it, the wiring
-- calls it unconditionally). The engine advances the duck ramp on the
-- FRAME LOOP with the raw wall-clock dt, OUTSIDE the frozen gate (it
-- decays during hitstop and the pause menu like the other real-time
-- effects — src/session/frame.rs :277-287), and re-applies into the
-- libraries only when a level actually moved.
function audio_tick(dt)
  if buses_tick(dt) then
    apply_all()
  end
end

-- === core wiring (the lines core.lua must add; docs/0114 registry style) ===
-- 1. PACKED_ORDER: "audio" is already listed (index 12) — no change. It
--    must pack AFTER sfx + music (the apply half reads their pool
--    globals at call time; indices 5/6 in the default list satisfy it).
-- 2. Pre-seeded frame state (next to `effect_tick = function(_dt) end`):
--      audio_tick = function(_dt) end
-- 3. love.update, immediately AFTER `effect_tick(dt)` (the engine ticks
--    the ramp on raw wall-clock dt, outside the hitstop gate — same
--    cadence as the effect timers):
--      audio_tick(dt)

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "audio",
  install = function(S)
    S.audio = audio
    S.__domains.audio = audio
  end,
}
