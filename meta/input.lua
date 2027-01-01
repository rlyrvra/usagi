---@meta
-- meta/input.lua (v1.4)
-- usagi.input API stubs for lua-language-server.
-- Declarations only; never executed.

---Abstract input actions. Each is a union over keyboard keys, gamepad
---buttons, and analog-stick directions:
---
---- LEFT:  arrow left, A, dpad left, left stick left
---- RIGHT: arrow right, D, dpad right, left stick right
---- UP:    arrow up, W, dpad up, left stick up
---- DOWN:  arrow down, S, dpad down, left stick down
---- BTN1:  Z, J; gamepad south face (Xbox A, PS Cross, Switch B)
---- BTN2:  X, K; gamepad east face  (Xbox B, PS Circle, Switch A)
---- BTN3:  C, L; gamepad north face (Xbox Y, PS Triangle, Switch X)
---- BTN4:  V, U; gamepad west face  (Xbox X, PS Square, Switch Y)
---- BTN5:  Q, I; left shoulder  (Xbox LB, PS L1, Switch L)
---- BTN6:  E, O; right shoulder (Xbox RB, PS R1, Switch R)
---- START: Esc, gamepad Start button (Xbox Menu, PS Options, Switch +)
---
---Mouse buttons (separate from the action constants above):
---
---- MOUSE_LEFT:   left mouse button
---- MOUSE_RIGHT:  right mouse button
---- MOUSE_MIDDLE: middle mouse button (wheel click)
---
---Source identifiers for `input.last_source()` and the source-aware
---`input.mapping_for`:
---
---- SOURCE_KEYBOARD: "keyboard"
---- SOURCE_GAMEPAD:  "gamepad"
---- SOURCE_TOUCH:    "touch" (a held finger slot; the overlay draws its own glyphs)
---@class Usagi.Input
---@field LEFT             integer
---@field RIGHT            integer
---@field UP               integer
---@field DOWN             integer
---@field BTN1             integer
---@field BTN2             integer
---@field BTN3             integer
---@field BTN4             integer
---@field BTN5             integer
---@field BTN6             integer
---@field START            integer
---@field MOUSE_LEFT       integer
---@field MOUSE_RIGHT      integer
---@field MOUSE_MIDDLE     integer
---@field SOURCE_KEYBOARD  string
---@field SOURCE_GAMEPAD   string
---@field SOURCE_TOUCH     string
---@field KEY_A            integer
---@field KEY_B            integer
---@field KEY_C            integer
---@field KEY_D            integer
---@field KEY_E            integer
---@field KEY_F            integer
---@field KEY_G            integer
---@field KEY_H            integer
---@field KEY_I            integer
---@field KEY_J            integer
---@field KEY_K            integer
---@field KEY_L            integer
---@field KEY_M            integer
---@field KEY_N            integer
---@field KEY_O            integer
---@field KEY_P            integer
---@field KEY_Q            integer
---@field KEY_R            integer
---@field KEY_S            integer
---@field KEY_T            integer
---@field KEY_U            integer
---@field KEY_V            integer
---@field KEY_W            integer
---@field KEY_X            integer
---@field KEY_Y            integer
---@field KEY_Z            integer
---@field KEY_0            integer
---@field KEY_1            integer
---@field KEY_2            integer
---@field KEY_3            integer
---@field KEY_4            integer
---@field KEY_5            integer
---@field KEY_6            integer
---@field KEY_7            integer
---@field KEY_8            integer
---@field KEY_9            integer
---@field KEY_F1           integer
---@field KEY_F2           integer
---@field KEY_F3           integer
---@field KEY_F4           integer
---@field KEY_F5           integer
---@field KEY_F6           integer
---@field KEY_F7           integer
---@field KEY_F8           integer
---@field KEY_F9           integer
---@field KEY_F10          integer
---@field KEY_F11          integer
---@field KEY_F12          integer
---@field KEY_SPACE        integer
---@field KEY_ENTER        integer
---@field KEY_ESCAPE       integer
---@field KEY_TAB          integer
---@field KEY_BACKSPACE    integer
---@field KEY_DELETE       integer
---@field KEY_LEFT         integer
---@field KEY_RIGHT        integer
---@field KEY_UP           integer
---@field KEY_DOWN         integer
---@field KEY_LSHIFT       integer
---@field KEY_RSHIFT       integer
---@field KEY_LCTRL        integer
---@field KEY_RCTRL        integer
---@field KEY_LALT         integer
---@field KEY_RALT         integer
---@field KEY_BACKTICK     integer
---@field KEY_MINUS        integer
---@field KEY_EQUAL        integer
---@field KEY_LBRACKET     integer
---@field KEY_RBRACKET     integer
---@field KEY_BACKSLASH    integer
---@field KEY_SEMICOLON    integer
---@field KEY_APOSTROPHE   integer
---@field KEY_COMMA        integer
---@field KEY_PERIOD       integer
---@field KEY_SLASH        integer
---@field MAX_TOUCHES      integer
input = {}

---Returns true the frame any source bound to `action` first went down.
---@param action integer  one of input.LEFT / RIGHT / UP / DOWN / BTN1..BTN6
---@return boolean
function input.pressed(action) end

---Returns true while any source bound to `action` is held.
---@param action integer  one of input.LEFT / RIGHT / UP / DOWN / BTN1..BTN6
---@return boolean
function input.held(action) end

---Returns true the frame any source bound to `action` first went up
---(transitioned from held to released). Mirrors `input.pressed` for the
---release edge.
---@param action integer  one of input.LEFT / RIGHT / UP / DOWN / BTN1..BTN6
---@return boolean
function input.released(action) end

---Label of the active input source's primary binding for `action` (e.g.
---"Z" on keyboard, "Pad-A" on gamepad). Honors any keymap remap the
---player set via the pause menu's Configure Keys flow. Useful for
---rendering contextual control prompts. Returns `nil` for unknown
---actions or when the active source has no binding for `action`.
---@param action integer  one of input.LEFT / RIGHT / UP / DOWN / BTN1 / BTN2 / BTN3
---@return string?
function input.mapping_for(action) end

---The input source that most recently fired any bound action. Returns
---`input.SOURCE_KEYBOARD` ("keyboard") or `input.SOURCE_GAMEPAD`
---("gamepad"). Switches only when a *bound* input fires, so menu keys
---and idle activity don't flip it.
---@return string  matches one of input.SOURCE_KEYBOARD / input.SOURCE_GAMEPAD
function input.last_source() end

---Cursor position in game-space pixels (so it lines up with `gfx.*`
---coords regardless of window size or pixel-perfect scaling). Returns
---two values: `x, y`. When the cursor sits over the letterbox bars,
---the values fall outside `0..usagi.GAME_W` / `0..usagi.GAME_H` —
---bounds-check before treating them as in-game coords.
---@return integer x  game-space x in pixels
---@return integer y  game-space y in pixels
function input.mouse() end

---True when the cursor is over the drawn game area. Returns false when
---the cursor is outside the window or over the letterbox bars (so it
---lines up with the in-bounds range of `input.mouse`). Handy for
---gating hover/click handling to the play area.
---@return boolean
function input.mouse_over() end

---Returns true while the given mouse button is held.
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_held(button) end

---Returns true the frame the given mouse button first went down.
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_pressed(button) end

---Returns true the frame the given mouse button first went up
---(transitioned from held to released).
---@param button integer  one of input.MOUSE_LEFT / input.MOUSE_RIGHT / input.MOUSE_MIDDLE
---@return boolean
function input.mouse_released(button) end

---Per-frame vertical scroll delta. Positive when scrolled up this
---frame, negative when down, 0 when no scroll. Floats are supported,
---so trackpad swipes can emit fractional values; match against `> 0`
---/ `< 0` rather than equality with 1 / -1.
---@return number
function input.mouse_scroll() end

---Returns true while the given keyboard key is held.
---
---Direct keyboard reads bypass the keymap override and gamepad
---bindings — prefer `input.held(action)` for game actions players
---should be able to remap or play with a controller. Use this for dev
---hotkeys (toggling debug overlays, F-key shortcuts) and for
---keyboard-and-mouse-only games.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_held(key) end

---Returns true the frame the given keyboard key first went down. See
---`input.key_held` for the bypass-the-keymap caveat.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_pressed(key) end

---Returns true the frame the given keyboard key first went up
---(transitioned from held to released). See `input.key_held` for the
---bypass-the-keymap caveat.
---@param key integer  one of the input.KEY_* constants
---@return boolean
function input.key_released(key) end

---Show or hide the OS cursor over the game window. Persists until
---changed. Callable from `_init` so games can hide the cursor before
---the first frame draws (e.g. when rendering a custom in-game cursor).
---@param visible boolean  true to show, false to hide
function input.set_mouse_visible(visible) end

---Returns true when the OS cursor is currently shown over the window.
---Reflects the latest `input.set_mouse_visible` call synchronously, so
---it's safe to use as part of a toggle:
---`input.set_mouse_visible(not input.mouse_visible())`.
---@return boolean
function input.mouse_visible() end

---Maximum number of finger slots the engine tracks. Matches raylib's
---`MAX_TOUCH_POINTS` (8 in shipped builds). Slots are 1-based: loop
---`for i = 1, input.MAX_TOUCHES` and guard each read on the position
---result, because slots can gap — see `input.touch`.
---@return integer
input.MAX_TOUCHES = 8

---Number of fingers currently down this frame. Returns `0` on non-touch
---devices and on any frame with no active touches — games must handle
---`0` gracefully. Positions are in game-space pixels (same inversion
---as `input.mouse`); touches landing on the letterbox bars yield
---out-of-bounds coords rather than being clamped.
---@return integer
function input.touch_count() end

---Game-space position of the finger in slot `idx`. Slots are 1-based and
---stable: a finger keeps its slot while it is down, and other fingers
---lifting never renumbers it (the engine tracks fingers by their
---per-finger id, not by raylib's raw slot array). A new finger takes the
---lowest free slot, so a single-finger game can just read slot 1.
---Returns `(nil, nil)` when the slot is empty; slots can gap, so loop
---over `1..input.MAX_TOUCHES` guarding on the result instead of
---indexing by `input.touch_count()`. On the release frame the slot
---still reports its last position, then frees the frame after.
---
---An index outside `1..input.MAX_TOUCHES` (including `0`) also reads as
---no touch, so an off-by-one cannot crash the game.
---
---On web, raylib synthesizes mouse events from touch. A tap fires
---`input.mouse_pressed(input.MOUSE_LEFT)` **and** `input.touch_pressed(1)`.
---Games that branch on touch should treat `input.mouse_*` as touch-mediated
---on web, not as a separate pointer.
---@param idx integer  1-based finger slot
---@return integer|nil x
---@return integer|nil y
function input.touch(idx) end

---True while the finger in slot `idx` is held. `false` for empty slots,
---out-of-range indices, and non-touch devices.
---@param idx integer  1-based finger slot
---@return boolean
function input.touch_held(idx) end

---True the frame the finger in slot `idx` first lands. `false` for empty
---slots and out-of-range indices.
---@param idx integer  1-based finger slot
---@return boolean
function input.touch_pressed(idx) end

---True the frame the finger in slot `idx` lifts. The slot still reports
---its last position through `input.touch(idx)` on that frame, so a
---release handler can act at the exact spot without caching positions.
---`false` for empty slots and out-of-range indices.
---@param idx integer  1-based finger slot
---@return boolean
function input.touch_released(idx) end
---Requests a gamepad rumble. Enhancement-only: returns `false` (never
---raises) when there is no gamepad, on platforms without a vibration
---story (web, Android, macOS), or when `duration` <= 0. `strength`
---clamps to 0..1; concurrent calls take the max remaining duration with
---the latest strength. Returns `true` when the rumble was queued.
---@param strength number  0..1, clamped
---@param duration number  seconds (> 0)
---@return boolean queued
function input.rumble(strength, duration) end

---Stops any pending rumble and zeroes a live motor. Always returns true
---(best-effort cancel, never an error).
---@return boolean stopped
function input.rumble_stop() end
