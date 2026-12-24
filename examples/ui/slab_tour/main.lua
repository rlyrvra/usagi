-- name = Slab Widget Tour
-- game_width = 320
-- game_height = 240

-- The E2.7 Slab backend tour (docs/0108): the vendored immediate-mode GUI
-- running on the engine's `love` bridge — windows with title bars, text
-- inputs (what hand-rolling never had), a layer tree, buttons, checkboxes,
-- combo boxes, sliders — drawn through gfx, driven through input, rendered
-- in the ACTIVE palette. Run: `just example ui/slab_tour`.
--
--   Mouse      move / click / drag the windows by their title bars
--   Wheel      scroll inside a window's region
--   Keys       type into the focused text input; ENTER commits the demo's
--              "spawn" text into the log window
--   ESC        clear the log
--
-- This example doubles as the bridge's living manual: every widget call
-- below is plain Slab; the only Usagi-specific pieces are the host
-- contract (love.pump -> Slab.Update -> Slab.Draw) and the
-- `love.pump(dt, slab)` relay.

local slab = require("slab")

local log_lines = {}
local combo_items = { "Player", "Coin", "Crate", "Enemy" }
local combo_index = 1
local checkbox_a = true
local checkbox_b = false
local slider_value = 50.0
local typed = "jump = 240"

local function log(line)
  log_lines[#log_lines + 1] = tostring(line)
  if #log_lines > 14 then
    table.remove(log_lines, 1)
  end
end

function _init()
  -- Globals survive live reload; _init re-runs on F5 only.
  if State == nil then
    State = { counter = 0 }
    log("slab " .. slab.GetVersion() .. " on usagi " .. usagi.PLATFORM)
    log("click buttons; type in the inspector")
  end
  Slab = Slab or slab
  Slab.Initialize({}, true)
end

function _update(dt)
  -- The host contract: pump input events into Slab first, then Update.
  love.pump(dt, slab)
  Slab.Update(dt)

  if input.key_pressed(input.KEY_ESCAPE) then
    log_lines = {}
    log("log cleared")
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.text("slab widget tour - " .. tostring(State.counter) .. " frames", 8, 4, gfx.COLOR_WHITE)

  -- The inspector: text inputs (the widgets hand-rolling never had),
  -- a slider, checkboxes, and a combo box.
  if Slab.BeginWindow('inspector', { Title = "Inspector", X = 6, Y = 14, AutoSizeWindow = false, W = 140, H = 170 }) then
    Slab.Text("spawn settings")
    if Slab.Input('spawn_text', { Text = typed, ReturnOnText = false, MultiLine = false, W = 120 }) then
      typed = Slab.GetInputText()
    end
    if Slab.Button("commit") then
      log("committed: " .. typed)
      State.counter = State.counter + 1
    end
    Slab.Separator()
    Slab.TextSelectable("checkbox A", { IsSelected = checkbox_a })
    if Slab.CheckBox(checkbox_a, "move on update") then
      checkbox_a = not checkbox_a
    end
    if Slab.CheckBox(checkbox_b, "debug overlay") then
      checkbox_b = not checkbox_b
    end
    Slab.Text("volume " .. string.format("%d", slider_value) .. "%")
    -- GetInputNumber reads the FOCUSED input's text, so it must be gated on
    -- the slider's modified-return (upstream's documented pattern) - an
    -- unconditional call would read 'spawn_text' and zero the slider.
    if Slab.InputNumberSlider('volume', slider_value, 0.0, 100.0, {}) then
      slider_value = Slab.GetInputNumber()
    end
    Slab.EndWindow()
  end

  -- The entity tree: Slab.BeginTree/EndTree with indentation (the
  -- chevrons come from sprites/slab_icons.png; without it they draw
  -- blank). Windows scroll natively when content overflows.
  if Slab.BeginWindow('world', { Title = "World", X = 154, Y = 14, AutoSizeWindow = false, W = 160, H = 170 }) then
    for i, name in ipairs(combo_items) do
      if Slab.BeginTree("tree_" .. name, { Label = name, IsOpen = i == 1 }) then
        Slab.TextSelectable("x = " .. (i * 32) .. " y = " .. (i * 16))
        Slab.TextSelectable("size = 12x14")
        Slab.EndTree()
      end
    end
    Slab.Separator()
    Slab.Text("combo: " .. combo_items[combo_index])
    if Slab.BeginComboBox('combo', { Selected = combo_items[combo_index] }) then
      for i, name in ipairs(combo_items) do
        if Slab.MenuItem(name) then
          combo_index = i
        end
      end
      Slab.EndComboBox()
    end
    Slab.EndWindow()
  end

  -- The log: a plain window; it grows scrollbars when the lines overflow
  -- (the region scroll the wheel drives).
  if Slab.BeginWindow('log', { Title = "Log", X = 6, Y = 190, AutoSizeWindow = false, W = 308, H = 44 }) then
    for _, line in ipairs(log_lines) do
      Slab.Text(line)
    end
    Slab.EndWindow()
  end

  -- (Bare widgets outside a BeginWindow are not a supported path in this
  -- Slab version - upstream's own demo only builds under windows.)

  -- Slab draws LAST: the overlay above the game's own picture.
  Slab.Draw()

  love.reset_frame()
end
