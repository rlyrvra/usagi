---@meta
-- meta/anim.lua (v1.0)
-- usagi anim API stubs for lua-language-server.
-- Declarations only; never executed.

---Sprite-clip animation machines on the engine's frame loop. Machines are
---plain tables (dumpable, save-shape safe); the seam advances machines
---registered with `anim.auto` right after `tween` and before `_update`
---with the same scaled dt, or the game advances them manually with
---`anim.update`. Sprite indices are `gfx.spr`-style 1-based sheet cells.
---Playback position survives live reload; F5 resets everything.
anim = {}

---Builds an animation machine from clip definitions. Each clip:
---`frames` (required, dense array of sprite indices), `fps` (required,
--> 0), `loop` (optional, default false), `on_complete` (optional string
---key resolved against the machine's owner table when a non-looping clip
---ends). Returns the machine (a plain table).
---@param defs table  `{ name = { frames, fps, loop?, on_complete? } }`
---@return table machine
function anim.new_machine(defs) end

---Marks a machine for engine ticking. Idempotent per machine; machines
---dropped from game state stop being ticked (weak registry).
---@param machine table
function anim.auto(machine) end

---Stops the seam from ticking a machine. Manual `anim.update` still works.
---@param machine table
function anim.halt(machine) end

---Starts (or restarts) a clip: position resets to its first frame, `done`
---clears. `owner` (optional) is the table `on_complete` keys resolve
---against — typically your `State`; it sticks on the machine for later
---plays until changed.
---@param machine table
---@param name string  clip name from `anim.new_machine`
---@param owner table|nil  table backing `on_complete` keys
function anim.play(machine, name, owner) end

---Advances one machine by `dt` game seconds. Manual call sites pass their
---own dt (e.g. the `_update` dt); auto machines are advanced by the seam.
---Fires `on_complete` once when a non-looping clip ends; a missing owner
---key errors naming it.
---@param machine table
---@param dt number  game seconds
function anim.update(machine, dt) end

---The current clip's sprite index for `gfx.spr` (1-based sheet cells), or
---nil when nothing is playing. A finished non-looping clip keeps
---returning its final index.
---@param machine table
---@return number|nil sprite_index
function anim.frame(machine) end

---True after a non-looping clip reached its last frame (and its
---on_complete fired, if any). Looping clips are never done.
---@param machine table
---@return boolean done
function anim.done(machine) end
