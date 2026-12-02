---@meta
-- meta/sfx.lua (v1.0)
-- usagi.sfx API stubs for lua-language-server.
-- Declarations only; never executed.

---@class Usagi.Sfx
sfx = {}

---Plays a sound effect by name. Names are file stems from the `sfx/`
---directory next to the game's main .lua (e.g. `sfx/jump.wav` → "jump").
---Unknown names silently no-op. Each sfx has a pool of 8 voices that
---overlap; the 9th simultaneous play steals the oldest.
---@param name string  file stem of a `.wav` under `sfx/`
function sfx.play(name) end

---Plays a sound effect with per-call volume, pitch, and pan. Useful
---for varied one-shot effects (random pitch on every step, panned
---positional cues, attenuated UI clicks) without committing extra
---`.wav` files.
---@param name   string  file stem of a `.wav` under `sfx/`
---@param volume number  `0..1` multiplier on the pause-menu sfx volume; `1.0` = identity
---@param pitch  number  pitch multiplier; `1.0` = identity, `0.5` = octave down, `2.0` = octave up
---@param pan    number  stereo pan; `-1` left, `0` center, `1` right
function sfx.play_ex(name, volume, pitch, pan) end

---Stops every playing voice of a sound effect. Unknown or idle names
---silently no-op.
---@param name string  file stem of a `.wav` under `sfx/`
function sfx.stop(name) end

---Stops every playing voice of every loaded sound effect.
function sfx.stop_all() end

---Returns true if any voice of the named sound effect is currently
---playing. False for unknown or idle names.
---@param name string  file stem of a `.wav` under `sfx/`
---@return boolean
function sfx.is_playing(name) end