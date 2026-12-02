---@meta
-- meta/music.lua (v1.0)
-- usagi.music API stubs for lua-language-server.
-- Declarations only; never executed.

---@class Usagi.Music
music = {}

---Plays a music track once and stops at the end. Names are file stems
---from the `music/` directory next to the game's main .lua (e.g.
---`music/intro.ogg` → "intro"). Recognized extensions: ogg, mp3, wav,
---flac. Stops the currently-playing track first if there is one.
---Unknown names silently no-op. Callable from `_init` so a title
---track can start the moment the window opens.
---@param name string  file stem under `music/`
function music.play(name) end

---Plays a music track and loops it forever. Stops the currently-
---playing track first. Callable from `_init`.
---@param name string  file stem under `music/`
function music.loop(name) end

---Stops whatever music is currently playing. No-op when nothing is.
function music.stop() end

---Plays a music track with initial volume / pitch / pan / loop
---settings. Replaces the simple `play` and `loop` for cases that need
---configuration; subsequent `music.mutate` calls modulate from these
---initial values.
---@param name    string   file stem under `music/`
---@param volume  number   `0..1` multiplier on the pause-menu music volume; `1.0` = identity
---@param pitch   number   pitch multiplier; `1.0` = identity
---@param pan     number   stereo pan; `-1` left, `0` center, `1` right
---@param looping boolean  `true` plays in a loop, `false` plays once
function music.play_ex(name, volume, pitch, pan, looping) end

---Modulates the currently-playing music's volume / pitch / pan in
---place. Replace semantics — each call sets the absolute current
---values. No-op when nothing is playing. Common uses: ducking volume
---during dialogue, pitch-warping during hitstun, fading on death.
---Track the params in your own game state if you want tweens; the
---engine doesn't expose getters by design.
---@param volume number  `0..1` multiplier on the pause-menu music volume
---@param pitch  number  pitch multiplier; `1.0` = identity
---@param pan    number  stereo pan; `-1` left, `0` center, `1` right
function music.mutate(volume, pitch, pan) end