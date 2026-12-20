---@meta
-- meta/audio.lua (v1.0)
-- usagi.audio API stubs for lua-language-server.
-- Declarations only; never executed.

---Bus levels between the game's call volume and the raylib voices (P2.2).
---Formula: `final = call x master(user level) x bus`. Two buses in v1:
---`"sfx"` and `"music"`. Every value clamps to 0..1. `music.mutate` is a
---per-track game modulator and composes on top of the bus; plain
---`music.play` resets the modulator but never the bus.
audio = {}

---Sets a bus level directly (0..1, clamped). Cancels any duck ramp on that
---bus - a hand set is an intentional override. Audible immediately.
---@param bus string  `"sfx"` or `"music"`
---@param v number    level 0..1
function audio.bus_volume(bus, v) end

---Reads a bus level. While a duck ramp is in flight this is the ramped
---value, not the target.
---@param bus string  `"sfx"` or `"music"`
---@return number
function audio.bus(bus) end

---Ramps a bus toward `to` over `seconds` (linear), then holds. Restarts
---from the current level when a new duck replaces it. A zero-second duck
---lands immediately. Dialog pattern: `audio.duck("music", 0.25, 0.6)`.
---@param bus string    `"sfx"` or `"music"`
---@param to number     target level 0..1
---@param seconds number  ramp duration in seconds (>= 0)
function audio.duck(bus, to, seconds) end

---Mutes a bus (level 0), remembering the prior level. Mute persists until
---`audio.unmute`; muting twice keeps the first remembered level.
---@param bus string  `"sfx"` or `"music"`
function audio.mute(bus) end

---Restores the level remembered by `audio.mute` (1.0 when there was none).
---@param bus string  `"sfx"` or `"music"`
function audio.unmute(bus) end

---Both bus levels as a table: `{ sfx = n, music = n }`.
---@return table
function audio.buses() end
