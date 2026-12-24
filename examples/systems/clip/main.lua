-- name = clip demo

-- `gfx.clip_begin` / `gfx.clip_end`: scissor inside the game RT, in game
-- pixels. Stack depth 1; the rect clamps to the RT; an unclosed clip is
-- closed at frame end automatically. The classic unblocks: minimap
-- panels, dialog portraits, scrolling boxes.
--   BTN1 / 1 -> toggle the minimap panel (clip on the map corner)
--   BTN2 / 2 -> toggle the scrolling ticker (clip + a moving text strip)
--   BTN3 / 3 -> toggle the nesting-error demo (a second begin inside the
--               first: the catchable error prints on screen)
--   Z (BTN5) -> clip HALF the screen red: probe with gfx.get_px in the
--               USAGI_CLIP_SMOKE=1 self-run
--
-- Smoke: USAGI_CLIP_SMOKE=1 runs frames, probes the clipped vs unclipped
-- halves via gfx.get_px, exits nonzero on failure.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.minimap = true
    State.ticker = true
    State.nesting_demo = false
    State.nesting_err = nil
    State.smoke = (os.getenv("USAGI_CLIP_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.smoke_result = nil
    State.x, State.y = 160, 90 -- the minimap blip's world position
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function draw_world()
  -- A busy world so clipping is visible: stripes + moving dots.
  for i = 0, 7 do
    gfx.rect_fill(0, i * 24, 320, 12, i % 2 == 0 and gfx.COLOR_DARK_BLUE or gfx.COLOR_DARK_GREEN)
  end
  for i = 0, 5 do
    local t = usagi.elapsed * 40 + i * 60
    gfx.circ_fill(20 + (t + i * 37) % 280, 30 + (i * 25) % 120, 3, gfx.COLOR_YELLOW)
  end
end

function _update(dt)
  -- The minimap blip orbits the world so the clipped panel shows motion.
  State.x = 160 + math.cos(usagi.elapsed * 0.8) * 140
  State.y = 90 + math.sin(usagi.elapsed * 0.8) * 70

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.minimap = not State.minimap
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.ticker = not State.ticker
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.nesting_demo = not State.nesting_demo
    State.nesting_err = nil
  end
  if input.pressed(input.BTN5) then
    log("half-screen clip toggled for one frame")
    State.half_probe = true
  end

  -- Smoke self-run: toggle the half-screen clip, then probe pixels from
  -- the PREVIOUS frame's snapshot (get_px reads frame N-1).
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 10 then
      State.half_probe = true
    elseif State.smoke_frame == 12 then
      local _, _, _, left = gfx.get_px(20, 90)
      local _, _, _, right = gfx.get_px(300, 90)
      if left ~= 0 and right == 0 then
        State.smoke_result = "PASS: left clipped (palette " .. left .. "), right untouched"
      else
        State.smoke_result = "FAIL: left=" .. tostring(left) .. " right=" .. tostring(right)
      end
      log(State.smoke_result)
      if State.smoke_result:sub(1, 4) == "FAIL" then
        error("USAGI_CLIP_SMOKE: " .. State.smoke_result)
      end
    elseif State.smoke_frame > 12 then
      State.half_probe = false
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  draw_world()

  -- Minimap panel: the world redrawn tiny inside a clipped corner.
  if State.minimap then
    gfx.rect_fill(240, 130, 72, 44, gfx.COLOR_BLACK)
    gfx.rect(240, 130, 72, 44, gfx.COLOR_WHITE)
    gfx.clip_begin(242, 132, 68, 40)
    -- Full-world drawing, clipped to the panel: the point of the demo.
    gfx.rect_fill(242, 132, 68, 40, gfx.COLOR_DARK_BLUE)
    for i = 0, 3 do
      gfx.rect_fill(242, 132 + i * 10, 68, 5, gfx.COLOR_DARK_GREEN)
    end
    gfx.circ_fill(242 + (State.x / 320) * 68, 132 + (State.y / 180) * 40, 2,
      gfx.COLOR_RED)
    gfx.clip_end()
  end

  -- Scrolling ticker: text wider than the box, clipped to the box.
  if State.ticker then
    gfx.rect(10, 150, 180, 12, gfx.COLOR_WHITE)
    gfx.clip_begin(11, 151, 178, 10)
    local offset = math.floor(usagi.elapsed * 30) % 240
    gfx.text("the quick brown fox jumps over the lazy dog 0123456789 ...", 11 - offset,
      152, gfx.COLOR_GREEN)
    gfx.clip_end()
  end

  -- Nesting error demo: the second begin is the catchable error.
  if State.nesting_demo then
    gfx.clip_begin(0, 0, 50, 50)
    local ok, err = pcall(function()
      gfx.clip_begin(60, 60, 20, 20)
    end)
    State.nesting_err = ok and "nesting unexpectedly allowed" or tostring(err)
    gfx.clip_end()
    gfx.text("nesting error: " .. (State.nesting_err or "-"), 4, 40, gfx.COLOR_ORANGE)
  end

  -- One-frame half-screen clip for the smoke probe.
  if State.half_probe then
    gfx.clip_begin(0, 0, 160, 180)
    gfx.rect_fill(0, 0, 160, 180, gfx.COLOR_RED)
    gfx.clip_end()
    State.half_probe = false
  end

  gfx.text("clip demo  1: minimap  2: ticker  3: nesting  Z: half clip", 4, 4,
    gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
