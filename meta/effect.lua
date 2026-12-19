---@meta
-- meta/effect.lua (v1.1)
-- usagi.effect API stubs for lua-language-server.
-- Declarations only; never executed.

---Engine-level juice primitives: hitstop, screen shake, flash, and
---slow-motion. Each call sets per-session state that decays once per
---frame. Stacking rule across all four: longer duration wins; for
---the magnitude param, the latest call wins. Spam-calling is safe.
effect = {}

---Freezes the game's `_update` loop for `time` seconds. `_draw` keeps
---running so the world stays on-screen. The classic juice trick for
---weighty hits: pair with `effect.screen_shake` and `effect.flash` on
---impact. If a longer hitstop is already in flight, this call is a
---no-op (longer wins).
---@param time number  seconds to freeze update
function effect.hitstop(time) end

---Shakes the rendered view for `time` seconds with up to `intensity`
---game-pixel offset. Magnitude decays linearly to zero across the
---duration. The shake is applied to the RT-to-screen blit, so
---overlays drawn outside the world (error overlay) stay
---stable.
---@param time      number  seconds to shake
---@param intensity number  maximum offset in game pixels (try 2-6)
function effect.screen_shake(time, intensity) end

---Flashes a full-screen overlay of palette color `color` over the
---rendered view for `time` seconds. Alpha decays linearly from
---opaque to transparent. White on hits, red on damage, etc.
---@param time  number   seconds the flash is visible
---@param color integer  a gfx.COLOR_* constant
function effect.flash(time, color) end

---Scales the `dt` passed to `_update` for `time` seconds. `scale=0.5`
---is half-speed; `scale=0` freezes update (use `effect.hitstop` for
---that explicitly); `scale>1` plays faster. Wall-clock decay is
---unaffected; the slow_mo timer itself counts down at real time.
---@param time  number  seconds the scale is applied
---@param scale number  dt multiplier; 0..1 for slow, >1 for fast
function effect.slow_mo(time, scale) end

---Cancels every active effect immediately (hitstop, screen_shake,
---flash, slow_mo). Useful on game-over, scene transitions, or
---anywhere lingering juice would clash with the new state. Reset and
---F5 / Ctrl+R already call this internally; this is the manual
---escape hatch.
function effect.stop() end

---Starts a scene transition: the screen covers (in-phase), holds covered,
---then reveals (out-phase). `seconds` is the PER-PHASE duration (total =
---seconds * 2 + hold); the transition plays at real time, unaffected by
---slow-mo. Kinds: "fade", "wipe_left" (cover enters from the right edge
---moving left), "wipe_right", "wipe_up" (enters from the bottom), "wipe_down",
---"iris" (the screen closes to a circle at opts.iris, default center). opts:
---`{ hold = seconds (default 0), iris = { x, y } }`. Poll
---`effect.transition_covered()` to swap scenes underneath without a pop; a
---new call replaces the one in flight; `effect.transition_cancel()` /
---`effect.stop()` / F5 clear it.
---@param seconds number  per-phase duration in seconds (> 0)
---@param kind string    "fade" | "wipe_left" | "wipe_right" | "wipe_up" | "wipe_down" | "iris"
---@param color integer?  a gfx.COLOR_* constant (default COLOR_TRUE_WHITE)
---@param opts table?    `{ hold = number, iris = { x, y } }`
function effect.transition(seconds, kind, color, opts) end

---True while the transition's hold window is active: the screen is fully
---covered, safe to swap scenes underneath.
---@return boolean covered
function effect.transition_covered() end

---Cancels the in-flight transition immediately (mid-cover: the screen
---uncovers instantly).
function effect.transition_cancel() end