-- === input ===

-- input module --------------------------------------------------------------
-- Phase 2A: action-mapped keyboard + gamepad. Mouse and direct-keyboard
-- come in Phase 2B.

-- --- input actions ---
input = {}

input.LEFT  = 1
input.RIGHT = 2
input.UP    = 3
input.DOWN  = 4
input.BTN1  = 5
input.BTN2  = 6
input.BTN3  = 7
input.BTN4  = 8
input.BTN5  = 9
input.BTN6  = 10
input.START = 11

-- Default action -> keyboard bindings, matching Usagi's defaults: each
-- action accepts arrow / WASD equivalents, with ZXC and JKL bound to
-- BTN1/BTN2/BTN3 on the home row.
ACTION_KEYS = {
  [input.LEFT]  = { "left", "a" },
  [input.RIGHT] = { "right", "d" },
  [input.UP]    = { "up", "w" },
  [input.DOWN]  = { "down", "s" },
  [input.BTN1]  = { "z", "j" },
  [input.BTN2]  = { "x", "k" },
  [input.BTN3]  = { "c", "l" },
  [input.BTN4]  = { "v", "u" },
  [input.BTN5]  = { "q", "i" },
  [input.BTN6]  = { "e", "o" },
  [input.START] = { "escape" },
}

-- SDL gamepad-mapped button bindings, mirroring Usagi's BINDINGS gamepad
-- portion (raylib's GAMEPAD_BUTTON_* names translated to SDL's names that
-- Love exposes via Joystick:isGamepadDown). BTN3 covers both Y and X face
-- buttons because either is easier to hit than the opposite corner.
ACTION_PAD_BUTTONS = {
  [input.LEFT]  = { "dpleft" },
  [input.RIGHT] = { "dpright" },
  [input.UP]    = { "dpup" },
  [input.DOWN]  = { "dpdown" },
  [input.BTN1]  = { "a" },
  [input.BTN2]  = { "b" },
  [input.BTN3]  = { "y" },
  [input.BTN4]  = { "x" },
  [input.BTN5]  = { "leftshoulder" },
  [input.BTN6]  = { "rightshoulder" },
  [input.START] = { "start" },
}

-- Analog stick → digital action thresholds. Only the four directionals
-- get stick bindings; BTN1/2/3 are button-only.
ACTION_PAD_AXES = {
  [input.LEFT]  = { axis = "leftx", sign = -1 },
  [input.RIGHT] = { axis = "leftx", sign = 1 },
  [input.UP]    = { axis = "lefty", sign = -1 },
  [input.DOWN]  = { axis = "lefty", sign = 1 },
}

-- Stick deflection past this magnitude counts as a digital action press
-- in either direction. Matches Usagi's default deadzone.
PAD_AXIS_DEADZONE = 0.3

-- All connected gamepad-capable joysticks. Inputs are OR'd across every
-- slot, so a Steam Deck plus an extra controller, or two controllers
-- sharing a couch, all feed the same action set.
connected_gamepads = {}

-- Detected family of the first connected pad; recomputed on connect /
-- disconnect so action_held and mapping_for can adapt without scanning
-- the gamepad name each call.
current_family = "xbox"

function detect_family(pad)
  local name = pad:getName():lower()
  if name:find("playstation") or name:find("dualshock")
      or name:find("dualsense") or name:find("sony") then
    return "playstation"
  end
  if name:find("switch") or name:find("nintendo")
      or name:find("joy-con") or name:find("pro controller") then
    return "nintendo"
  end
  return "xbox"
end

function refresh_gamepads()
  connected_gamepads = {}
  for _, j in ipairs(love.joystick.getJoysticks()) do
    if j:isGamepad() then
      connected_gamepads[#connected_gamepads + 1] = j
    end
  end
  current_family = connected_gamepads[1]
      and detect_family(connected_gamepads[1])
      or "xbox"
end

function love.joystickadded(_) refresh_gamepads() end
function love.joystickremoved(_) refresh_gamepads() end

-- Returns the SDL button names that fire `action` on the active family.
-- Nintendo controllers physically swap south/east vs Xbox/PlayStation:
-- the button printed "A" sits at the east position (SDL "b"), and "B"
-- sits at the south position (SDL "a"). We swap our BTN1/BTN2 button
-- lists so the player's "press A to confirm" expectation holds
-- regardless of which controller they brought to the couch.
function pad_buttons_for(action)
  if current_family == "nintendo" then
    if action == input.BTN1 then return { "b" } end
    if action == input.BTN2 then return { "a" } end
  end
  return ACTION_PAD_BUTTONS[action]
end

function action_held(action)
  local keys = ACTION_KEYS[action]
  if keys then
    for _, k in ipairs(keys) do
      if love.keyboard.isDown(k) then return true end
    end
  end
  local buttons = pad_buttons_for(action)
  local axis = ACTION_PAD_AXES[action]
  for _, pad in ipairs(connected_gamepads) do
    if buttons then
      for _, b in ipairs(buttons) do
        if pad:isGamepadDown(b) then return true end
      end
    end
    if axis then
      local v = pad:getGamepadAxis(axis.axis)
      if axis.sign < 0 and v <= -PAD_AXIS_DEADZONE then return true end
      if axis.sign > 0 and v >= PAD_AXIS_DEADZONE then return true end
    end
  end
  return false
end

-- Tracks "was this action held at the start of this frame?" so that
-- pressed/released can return single-frame transitions. Updated at the
-- tail of love.update.
last_action_state = {}
-- Buffered action transitions. Populated by:
--   1. love.keypressed / love.keyreleased       (keyboard-bound actions)
--   2. love.gamepadpressed / love.gamepadreleased (pad button actions)
--   3. Polling diff at tail of love.update      (analog stick transitions,
--                                                and a safety net for
--                                                any events the game may
--                                                have clobbered)
-- Cleared at the tail of love.draw so BOTH _update and _draw see the
-- press before it's discarded. Without this, input.pressed only works
-- inside _update — the state-diff gets snapshotted away before _draw.
frame_action_pressed = {}
frame_action_released = {}

function input.held(action)
  return action_held(action)
end

function input.pressed(action)
  if frame_action_pressed[action] then return true end
  -- Fallback for the tiny window inside _update before polling runs:
  -- catches the transition even if no event was buffered yet.
  return action_held(action) and not last_action_state[action]
end

function input.released(action)
  if frame_action_released[action] then return true end
  return (not action_held(action)) and last_action_state[action] == true
end

-- --- input direct keys ---

-- Direct keyboard -----------------------------------------------------------
-- Usagi uses numeric constants for KEY_*. We assign unique integers here so
-- the game's type checks (e.g. `type(key) == "number"`) pass, and map them
-- to Love's string key names for the actual `love.keyboard.isDown` checks.

KEY_TO_LOVE = {}

next_key_id = 100
function reg(love_name)
    next_key_id = next_key_id + 1
    KEY_TO_LOVE[next_key_id] = love_name
    return next_key_id
end

input.KEY_A = reg("a"); input.KEY_B = reg("b"); input.KEY_C = reg("c"); input.KEY_D = reg("d")
input.KEY_E = reg("e"); input.KEY_F = reg("f"); input.KEY_G = reg("g"); input.KEY_H = reg("h")
input.KEY_I = reg("i"); input.KEY_J = reg("j"); input.KEY_K = reg("k"); input.KEY_L = reg("l")
input.KEY_M = reg("m"); input.KEY_N = reg("n"); input.KEY_O = reg("o"); input.KEY_P = reg("p")
input.KEY_Q = reg("q"); input.KEY_R = reg("r"); input.KEY_S = reg("s"); input.KEY_T = reg("t")
input.KEY_U = reg("u"); input.KEY_V = reg("v"); input.KEY_W = reg("w"); input.KEY_X = reg("x")
input.KEY_Y = reg("y"); input.KEY_Z = reg("z")

input.KEY_0 = reg("0"); input.KEY_1 = reg("1"); input.KEY_2 = reg("2"); input.KEY_3 = reg("3")
input.KEY_4 = reg("4"); input.KEY_5 = reg("5"); input.KEY_6 = reg("6"); input.KEY_7 = reg("7")
input.KEY_8 = reg("8"); input.KEY_9 = reg("9")

input.KEY_F1 = reg("f1"); input.KEY_F2 = reg("f2"); input.KEY_F3 = reg("f3")
input.KEY_F4 = reg("f4"); input.KEY_F5 = reg("f5"); input.KEY_F6 = reg("f6")
input.KEY_F7 = reg("f7"); input.KEY_F8 = reg("f8"); input.KEY_F9 = reg("f9")
input.KEY_F10 = reg("f10"); input.KEY_F11 = reg("f11"); input.KEY_F12 = reg("f12")

input.KEY_SPACE = reg("space")
input.KEY_ENTER = reg("return")
input.KEY_ESCAPE = reg("escape")
input.KEY_TAB = reg("tab")
input.KEY_BACKSPACE = reg("backspace")
input.KEY_DELETE = reg("delete")

input.KEY_LEFT = reg("left")
input.KEY_RIGHT = reg("right")
input.KEY_UP = reg("up")
input.KEY_DOWN = reg("down")

input.KEY_LSHIFT = reg("lshift"); input.KEY_RSHIFT = reg("rshift")
input.KEY_LCTRL  = reg("lctrl");  input.KEY_RCTRL  = reg("rctrl")
input.KEY_LALT   = reg("lalt");   input.KEY_RALT   = reg("ralt")

input.KEY_BACKTICK = reg("`")
input.KEY_MINUS = reg("-")
input.KEY_EQUAL = reg("=")
input.KEY_LBRACKET = reg("[")
input.KEY_RBRACKET = reg("]")
input.KEY_BACKSLASH = reg("\\")
input.KEY_SEMICOLON = reg(";")
input.KEY_APOSTROPHE = reg("'")
input.KEY_COMMA = reg(",")
input.KEY_PERIOD = reg(".")
input.KEY_SLASH = reg("/")

-- Lazy tracking: only keys queried since boot are snapshot each frame.
-- Cheaper than scanning all 75 every update.
tracked_keys = {}
last_key_state = {}
-- Event-buffered key input. Polling love.keyboard.isDown() once per frame
-- misses fast taps and reads stale as soon as last_key_state is snapshotted
-- at the end of love.update. If the game checks input from _draw (the usual
-- place for UI/search boxes) the press is already in last_key_state and
-- key_pressed returns false. Buffering keypressed events catches every
-- physical press regardless of where the game reads it.
frame_key_pressed  = {}
frame_key_released = {}

function input.key_held(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  return love_key and love.keyboard.isDown(love_key) or false
end

function input.key_pressed(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  if not love_key then return false end
  -- Event path: a keypressed event fired this frame is a definitive press.
  if frame_key_pressed[love_key] then return true end
  -- Fallback: polling diff against last frame's snapshot. Catches presses
  -- that were already down when our event handler installed (e.g. on the
  -- very first frame).
  return love.keyboard.isDown(love_key) and not last_key_state[key]
end

function input.key_released(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  if not love_key then return false end
  if frame_key_released[love_key] then return true end
  return (not love.keyboard.isDown(love_key)) and last_key_state[key] == true
end

-- --- input mouse ---

-- Mouse ---------------------------------------------------------------------
-- Usagi numbers MOUSE_LEFT=0, RIGHT=1, MIDDLE=2; Love uses 1, 2, 3. Use
-- Love's numbering directly so the user passes constants and we don't
-- have to translate.

mouse_pressed_this_frame = {}
mouse_released_this_frame = {}

function love.mousepressed(x, y, button, istouch)
    mouse_pressed_this_frame[button] = true
end

function love.mousereleased(x, y, button, istouch)
    mouse_released_this_frame[button] = true
end

input.MOUSE_LEFT   = 1
input.MOUSE_RIGHT  = 2
input.MOUSE_MIDDLE = 3

-- Mouse position in canvas (game) coordinates. Translates from window
-- pixels through the upscale/letterbox transform applied in love.draw.
function input.mouse()
  local mx, my = love.mouse.getPosition()
  local cx = math.floor((mx - letterbox_x) / scale)
  local cy = math.floor((my - letterbox_y) / scale)
  return cx, cy
end

-- True when the cursor is over the drawn game area: inside the window
-- (hasMouseFocus mirrors Usagi's is_cursor_on_screen check) and within
-- the canvas bounds rather than the letterbox bars.
function input.mouse_over()
  if not love.window.hasMouseFocus() then return false end
  local cx, cy = input.mouse()
  return cx >= 0 and cy >= 0 and cx < usagi.GAME_W and cy < usagi.GAME_H
end

last_mouse_state = {}
-- Usagi numbers MOUSE_LEFT=0, RIGHT=1, MIDDLE=2; Love uses 1, 2, 3.
-- Expose Usagi's numbering and translate at the boundary so games that
-- hardcode 0 or compare against the constant behave identically.
input.MOUSE_LEFT   = 0
input.MOUSE_RIGHT  = 1
input.MOUSE_MIDDLE = 2

MOUSE_TO_LOVE = { [0] = 1, [1] = 2, [2] = 3 }

function input.mouse_held(button)
  local lb = MOUSE_TO_LOVE[button]
  if not lb then return false end
  return love.mouse.isDown(lb)
end

function input.mouse_pressed(button)
  local lb = MOUSE_TO_LOVE[button]
  return lb ~= nil and mouse_pressed_this_frame[lb] == true
end

function input.mouse_released(button)
  local lb = MOUSE_TO_LOVE[button]
  return lb ~= nil and mouse_released_this_frame[lb] == true
end

-- Per-frame vertical scroll delta. love.wheelmoved fires per OS scroll
-- event; we accumulate over the frame and reset at the tail of
-- love.draw so _update / _draw within the same frame see the same
-- value.
scroll_delta = 0.0

function input.mouse_scroll()
  return scroll_delta
end

function love.wheelmoved(_dx, dy)
  scroll_delta = scroll_delta + dy
end

function input.set_mouse_visible(visible)
  love.mouse.setVisible(visible)
end

function input.mouse_visible()
  return love.mouse.isVisible()
end

-- Touch ---------------------------------------------------------------------
-- Love delivers touch through events with arbitrary finger IDs; the engine's
-- API is a compact 0-based index. We keep a map from Love ID to position,
-- then compact to indices on every change, matching raylib's
-- GetTouchPosition array semantics. Positions are translated to game-space
-- via the same letterbox inversion as input.mouse().
--
-- Edge detection is the same per-frame diff the engine uses: touch_prev_held
-- is snapshotted at the end of love.draw, and touch_pressed / touch_released
-- read that against the current held set. Matches raylib's contract that
-- "a finger lifting can reorder the remaining fingers".

input.MAX_TOUCHES = 10

touch_fingers = {}     -- love finger id -> { x, y }
touch_index_pos = {}   -- compact 0-based index -> { x, y }
touch_index_held = {}  -- compact 0-based index -> true
touch_prev_held = {}   -- previous frame's held set

function rebuild_touch_indices()
  touch_index_pos = {}
  touch_index_held = {}
  local i = 0
  for _, info in pairs(touch_fingers) do
    if i >= input.MAX_TOUCHES then break end
    touch_index_pos[i] = { x = info.x, y = info.y }
    touch_index_held[i] = true
    i = i + 1
  end
end

function screen_to_game_touch(sx, sy)
  return math.floor((sx - letterbox_x) / scale),
         math.floor((sy - letterbox_y) / scale)
end

function on_touch_pressed(id, sx, sy)
  if touch_fingers[id] then return end
  local cx, cy = screen_to_game_touch(sx, sy)
  touch_fingers[id] = { x = cx, y = cy }
  rebuild_touch_indices()
end

function on_touch_moved(id, sx, sy)
  if not touch_fingers[id] then return end
  local cx, cy = screen_to_game_touch(sx, sy)
  touch_fingers[id] = { x = cx, y = cy }
  rebuild_touch_indices()
end

function on_touch_released(id)
  if not touch_fingers[id] then return end
  touch_fingers[id] = nil
  rebuild_touch_indices()
end

function input.touch_count()
  local n = 0
  for _ in pairs(touch_index_held) do n = n + 1 end
  return n
end

function input.touch(i)
  local p = touch_index_pos[i]
  if p then return p.x, p.y end
  return nil, nil
end

function input.touch_held(i)
  return touch_index_held[i] == true
end

function input.touch_pressed(i)
  return touch_index_held[i] == true and touch_prev_held[i] ~= true
end

function input.touch_released(i)
  return touch_index_held[i] ~= true and touch_prev_held[i] == true
end

-- --- input source / mapping ---

-- last_source / mapping_for -------------------------------------------------

input.SOURCE_KEYBOARD = "keyboard"
input.SOURCE_GAMEPAD = "gamepad"

current_source = "keyboard"

function any_action_keyboard_active()
  for action = input.LEFT, input.START do
    for _, k in ipairs(ACTION_KEYS[action]) do
      if love.keyboard.isDown(k) then return true end
    end
  end
  return false
end

function any_action_gamepad_active()
  for _, pad in ipairs(connected_gamepads) do
    for action = input.LEFT, input.START do
      local buttons = pad_buttons_for(action)
      if buttons then
        for _, b in ipairs(buttons) do
          if pad:isGamepadDown(b) then return true end
        end
      end
      local axis = ACTION_PAD_AXES[action]
      if axis then
        local v = pad:getGamepadAxis(axis.axis)
        if axis.sign < 0 and v <= -PAD_AXIS_DEADZONE then return true end
        if axis.sign > 0 and v >= PAD_AXIS_DEADZONE then return true end
      end
    end
  end
  return false
end

function update_current_source()
  -- Gamepad wins ties: a player actively pressing the pad is more
  -- deliberate than ambient keyboard hold. If neither fires this
  -- frame, the previous source sticks so stray Esc / F-key presses
  -- can't flip the indicator.
  if any_action_gamepad_active() then
    current_source = "gamepad"
  elseif any_action_keyboard_active() then
    current_source = "keyboard"
  end
end

function input.last_source()
  return current_source
end

KEY_LABELS = {
  ["left"] = "Left", ["right"] = "Right", ["up"] = "Up", ["down"] = "Down",
  ["space"] = "Space", ["return"] = "Enter", ["escape"] = "Escape",
  ["tab"] = "Tab", ["backspace"] = "Backspace", ["delete"] = "Delete",
  ["lshift"] = "LShift", ["rshift"] = "RShift",
  ["lctrl"] = "LCtrl",   ["rctrl"] = "RCtrl",
  ["lalt"] = "LAlt",     ["ralt"] = "RAlt",
  ["`"] = "Backtick", ["-"] = "Minus", ["="] = "Equal",
  ["["] = "LBracket", ["]"] = "RBracket", ["\\"] = "Backslash",
  [";"] = "Semicolon", ["'"] = "Apostrophe",
  [","] = "Comma", ["."] = "Period", ["/"] = "Slash",
}

PAD_BUTTON_LABELS = {
  xbox = {
    a = "A", b = "B", x = "X", y = "Y",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "LB", rightshoulder = "RB",
    start = "Start",
  },
  playstation = {
    a = "Cross", b = "Circle", x = "Square", y = "Triangle",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "L1", rightshoulder = "R1", start = "Start"
  },
  nintendo = {
    -- Physical-layout labels matching what's printed on the controller.
    -- SDL's A/B/X/Y in Nintendo gamepads are the abstract south/east/
    -- west/north positions, which differ from Nintendo's printed names.
    a = "B", b = "A", x = "Y", y = "X",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "L", rightshoulder = "R", start = "Start"
  },
}

function input.mapping_for(action)
  if current_source == "keyboard" then
    local keys = ACTION_KEYS[action]
    if keys and keys[1] then
      local k = keys[1]
      return KEY_LABELS[k] or k:upper()
    end
    return nil
  end
  local labels = PAD_BUTTON_LABELS[current_family]
  local buttons = pad_buttons_for(action)
  if buttons and buttons[1] then
    return labels[buttons[1]] or buttons[1]
  end
  local axis = ACTION_PAD_AXES[action]
  if axis then
    if axis.axis == "leftx" then return axis.sign < 0 and "Left" or "Right" end
    return axis.sign < 0 and "Up" or "Down"
  end
  return nil
end

-- --- input rumble ---

-- input.rumble(strength, duration) (docs/0003 P2.3) on Love's joystick
-- vibration (Joystick:setVibration, LOVE 11+). The engine clamps to
-- 0..1 and takes no-op paths on platforms without motors; the shim
-- mirrors that: clamped, first connected joystick, silent no-op (false)
-- when there is no pad or Love does not expose the API.
function input.rumble(strength, duration)
  strength = math.max(0, math.min(1, strength or 0))
  if not duration or duration <= 0 then return false end
  local ok, pads = pcall(love.joystick.getJoysticks)
  if not ok or not pads or #pads == 0 then return false end
  local pad = pads[1]
  if not pad or not pad.setVibration then return false end
  -- Love splits left/right motors; the engine's single strength maps to
  -- both motors equally.
  local ok2 = pcall(pad.setVibration, pad, strength, strength, duration)
  return ok2 or false
end

function input.rumble_stop()
  local ok, pads = pcall(love.joystick.getJoysticks)
  if not ok or not pads then return false end
  for _, pad in ipairs(pads) do
    if pad.setVibration then pcall(pad.setVibration, pad, 0, 0) end
  end
  return true
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "input",
  install = function(S)
    S.input = input
    S.__domains.input = input
  end,
}
